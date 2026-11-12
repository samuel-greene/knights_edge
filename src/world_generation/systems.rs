use super::archipelago::{Archipelago, Island, IslandClimate};
use crate::{
    daycycle::DayCycle,
    noise::{WorldNoiseFunctions, white_noise_2d},
    tile_entities::{spawn_torch, spawn_wild_berry_bush},
    world_generation::{
        BiomeType, CHUNK_SIZE, CHUNK_SIZE_USIZE, Chunk, FoliageType, GeneratedChunkEntities,
        GenerationFrameBudget, GenerationPhase, PhysicalWorld, TileType, WORLD_MAX_CHUNK,
        WORLD_MIN_CHUNK, WorldGenerationProgress,
    },
};
use bevy::prelude::*;
use std::collections::HashSet;

/// Elevation at the waterline. Tiles at or below this value become ocean.
pub const SEA_LEVEL: f32 = 0.0;
/// Height above sea level that remains sand beach before land biomes begin.
const BACK_SHORE: f32 = 8.0;
/// Radius searched around each sampled source to find the highest nearby land tile.
const RIVER_SOURCE_SEARCH_RADIUS: i32 = 24;
/// Safety cap for a river path; the ocean ring is reached well before this limit.
const MAX_RIVER_LENGTH_TILES: usize = 2_048;
/// Distance between terrain-guided channel samples, in tiles.
const RIVER_GUIDE_STEP: f32 = 2.0;
/// Lateral reach of broad meanders; each source varies this by up to 16 tiles.
const RIVER_MEANDER_AMPLITUDE: f32 = 38.0;
/// Distance along the drainage axis between bends, varied per source.
const RIVER_MEANDER_WAVELENGTH: f32 = 140.0;
/// Local valley search on either side of the meandering guide.
const RIVER_VALLEY_SEARCH_RADIUS: i32 = 24;
/// River width at its highland source, in tiles.
const RIVER_SOURCE_WIDTH: i32 = 1;
/// Largest river outlet width, used to verify the widening algorithm.
#[cfg(test)]
const RIVER_MOUTH_WIDTH: i32 = 8;
/// Banks at or below this elevation are sandy; higher banks are rocky.
const RIVER_SAND_BANK_ELEVATION: f32 = 16.0;

// Non system helper function
fn generate_chunk(
    chunk_coord: IVec2,
    world_data: &mut PhysicalWorld,
    noise_functions: &WorldNoiseFunctions,
    archipelago: &Archipelago,
) {
    // Ocean-only chunks need shelf depths, but none of the inland noise maps.
    let center = (chunk_coord * CHUNK_SIZE as i32).as_vec2() + Vec2::splat(CHUNK_SIZE as f32 / 2.0);
    let has_land = archipelago.islands.iter().any(|island| {
        let distance =
            ((island.center - center).abs() - Vec2::splat(CHUNK_SIZE as f32 / 2.0)).max(Vec2::ZERO);
        distance.length_squared() <= island.land_extent().powi(2)
    });
    let empty = [[0.0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
    let mut height_data = if has_land {
        noise_functions.gen_chunk_height(chunk_coord)
    } else {
        empty
    };
    let moist_data = if has_land {
        noise_functions.gen_chunk_moisture(chunk_coord)
    } else {
        empty
    };
    let dirt_patch_data = if has_land {
        noise_functions.gen_chunk_dirt_patches(chunk_coord)
    } else {
        empty
    };
    let dense_grass_patch_data = if has_land {
        noise_functions.gen_chunk_dense_grass_patches(chunk_coord)
    } else {
        empty
    };

    let mut tile_data = [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
    let mut foliage_data = [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
    let mut biome_data = [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];

    for x in 0..CHUNK_SIZE_USIZE {
        for y in 0..CHUNK_SIZE_USIZE {
            let world_position = IVec2::new(
                chunk_coord.x * CHUNK_SIZE as i32 + x as i32,
                chunk_coord.y * CHUNK_SIZE as i32 + y as i32,
            );

            let (island, height_value) = archipelago.sample(world_position, height_data[y][x]);
            height_data[y][x] = height_value;
            let moist_value = moist_data[y][x];
            let dirt_patch_value = dirt_patch_data[y][x];
            let dense_grass_patch_value = dense_grass_patch_data[y][x];
            let foliage_noise = white_noise_2d(world_position.x, world_position.y);

            // 1. Determine the Biome
            let biome = determine_biome(height_value, island.climate, moist_value);
            biome_data[y][x] = biome;

            // 2. Base Terrain & Foliage Generation based on Biome
            match biome {
                BiomeType::Ocean => {
                    tile_data[y][x] = TileType::Water;
                }
                BiomeType::Beach => {
                    tile_data[y][x] = TileType::Sand;
                    if foliage_noise > 0.98 {
                        foliage_data[y][x] = Some(FoliageType::Stone);
                    }
                }
                BiomeType::Desert | BiomeType::DryScrub => {
                    tile_data[y][x] = if biome == BiomeType::Desert && dirt_patch_value <= 0.56 {
                        TileType::Sand
                    } else {
                        TileType::DryGrass
                    };
                    if foliage_noise > 0.98 {
                        foliage_data[y][x] = Some(FoliageType::Stone);
                    } else if foliage_noise > 0.94 {
                        foliage_data[y][x] = Some(FoliageType::SmallCactus);
                    } else if biome == BiomeType::DryScrub && foliage_noise > 0.82 {
                        foliage_data[y][x] = Some(FoliageType::DeadGrass);
                    }
                }
                BiomeType::Tundra | BiomeType::Taiga => {
                    tile_data[y][x] = if dirt_patch_value < 0.35 {
                        TileType::Snow
                    } else {
                        TileType::TundraGrass
                    };
                    if biome == BiomeType::Taiga && foliage_noise > 0.88 {
                        foliage_data[y][x] = Some(FoliageType::SpruceTree);
                    } else if foliage_noise > 0.97 {
                        foliage_data[y][x] = Some(FoliageType::Stone);
                    } else if foliage_noise > 0.87 {
                        foliage_data[y][x] = Some(FoliageType::DeadGrass);
                    }
                }
                BiomeType::ScorchedDesert => {
                    tile_data[y][x] = TileType::Stone;
                    if foliage_noise > 0.98 {
                        foliage_data[y][x] = Some(FoliageType::Stone);
                    } else if foliage_noise > 0.93 {
                        foliage_data[y][x] = Some(FoliageType::DeadGrass);
                    } else if foliage_noise > 0.90 {
                        foliage_data[y][x] = Some(FoliageType::SmallCactus);
                    }
                }
                BiomeType::Plains => {
                    tile_data[y][x] = TileType::Grass;
                    if dense_grass_patch_value > 0.63 && foliage_noise > 0.28 {
                        foliage_data[y][x] = Some(FoliageType::DenseGrass);
                    } else if foliage_noise > 0.95 {
                        foliage_data[y][x] = Some(FoliageType::PinkFlower);
                    } else if foliage_noise > 0.90 {
                        foliage_data[y][x] = Some(FoliageType::Dandelion);
                    } else if foliage_noise > 0.85 {
                        foliage_data[y][x] = Some(FoliageType::TallGrass);
                    } else if foliage_noise > 0.80 {
                        foliage_data[y][x] = Some(FoliageType::SmallFlowers);
                    }
                }
                BiomeType::Forest => {
                    tile_data[y][x] = TileType::Grass;
                    if dense_grass_patch_value > 0.68 && foliage_noise > 0.32 {
                        foliage_data[y][x] = Some(FoliageType::DenseGrass);
                    } else if foliage_noise > 0.95 {
                        foliage_data[y][x] = Some(FoliageType::PinkFlower);
                    } else if foliage_noise > 0.88 {
                        foliage_data[y][x] = Some(FoliageType::TallGrass);
                    } else if foliage_noise > 0.85 {
                        foliage_data[y][x] = Some(if coin_flip(x as i32, y as i32) {
                            FoliageType::BirchTree
                        } else {
                            FoliageType::OakTree
                        });
                    } else if foliage_noise > 0.80 {
                        foliage_data[y][x] = Some(FoliageType::SmallFlowers);
                    }
                }
                BiomeType::Snow => {
                    tile_data[y][x] = TileType::Snow;
                    if foliage_noise > 0.98 {
                        foliage_data[y][x] = Some(FoliageType::SpruceTree);
                    } else if foliage_noise > 0.96 {
                        foliage_data[y][x] = Some(FoliageType::Stone);
                    } else if foliage_noise > 0.93 {
                        foliage_data[y][x] = Some(FoliageType::DeadGrass);
                    }
                }
            }

            // 3. Post-Processing Overlays
            if height_value >= BACK_SHORE {
                // --- MICRO-FEATURE: Dirt Patches (RESTRICTED TO FOREST AND PLAINS) ---
                if dirt_patch_value >= 0.7
                    && (biome == BiomeType::Forest || biome == BiomeType::Plains)
                {
                    tile_data[y][x] = TileType::Dirt;

                    // Clear base biome foliage to replace with rocks
                    foliage_data[y][x] = None;

                    if foliage_noise > 0.95 {
                        foliage_data[y][x] = Some(FoliageType::Stone);
                    }
                }
                if dirt_patch_value <= 0.3 && biome == BiomeType::Forest {
                    // lush patch
                    tile_data[y][x] = TileType::LushGrass;

                    foliage_data[y][x] = None;

                    if foliage_noise > 0.80 {
                        foliage_data[y][x] = Some(FoliageType::TallGrass);
                    } else if foliage_noise > 0.76 {
                        foliage_data[y][x] = Some(FoliageType::PinkFlower);
                    } else if foliage_noise > 0.73 {
                        foliage_data[y][x] = Some(if coin_flip(x as i32, y as i32) {
                            FoliageType::BirchTree
                        } else {
                            FoliageType::OakTree
                        });
                    } else if foliage_noise > 0.68 {
                        foliage_data[y][x] = Some(FoliageType::SmallFlowers);
                    }
                }
            }
        }
    }

    let chunk = Chunk {
        elevation: height_data,
        tiles: tile_data,
        foliage: foliage_data,
        biome: biome_data,
    };
    world_data.insert_chunk(chunk_coord, chunk);
}

fn coin_flip(x: i32, y: i32) -> bool {
    white_noise_2d(x + 1000, y - 1000) > 0.5
}

fn determine_biome(elevation: f32, climate: IslandClimate, moisture: f32) -> BiomeType {
    if elevation <= SEA_LEVEL {
        return BiomeType::Ocean;
    }
    if elevation < BACK_SHORE {
        return BiomeType::Beach;
    }
    match climate {
        IslandClimate::Temperate => {
            if moisture > 0.52 {
                BiomeType::Forest
            } else {
                BiomeType::Plains
            }
        }
        IslandClimate::Arid => {
            if elevation > 145.0 && moisture < 0.48 {
                BiomeType::ScorchedDesert
            } else if moisture > 0.57 {
                BiomeType::DryScrub
            } else {
                BiomeType::Desert
            }
        }
        IslandClimate::Tundra => {
            if elevation > 135.0 || moisture < 0.38 {
                BiomeType::Snow
            } else if moisture > 0.55 {
                BiomeType::Taiga
            } else {
                BiomeType::Tundra
            }
        }
    }
}

/// Each island chooses its own highland sources, drainage directions and widths.
#[cfg(test)]
fn carve_rivers(world: &mut PhysicalWorld, archipelago: &Archipelago) {
    for island in &archipelago.islands {
        for index in 0..island.river_count() {
            carve_island_river(world, island, index);
        }
    }
}

fn carve_island_river(world: &mut PhysicalWorld, island: &Island, index: usize) {
    if let Some(source) = find_river_source(world, island.river_candidate(index)) {
        let path = trace_river_path(world, source, island.center);
        let tiles = widen_river_path(&path, island.river_mouth_width());
        for position in &tiles {
            world.set_tile(*position, TileType::Water);
            world.remove_foliage(*position);
        }
        paint_river_banks(world, &tiles);
    }
}

fn find_river_source(world: &PhysicalWorld, candidate: IVec2) -> Option<IVec2> {
    let mut highest = None;

    for y in -RIVER_SOURCE_SEARCH_RADIUS..=RIVER_SOURCE_SEARCH_RADIUS {
        for x in -RIVER_SOURCE_SEARCH_RADIUS..=RIVER_SOURCE_SEARCH_RADIUS {
            let position = candidate + IVec2::new(x, y);
            let Some(elevation) = world.get_elevation(position) else {
                continue;
            };

            if elevation > SEA_LEVEL
                && world.get_tile(position) != Some(TileType::Water)
                && highest.is_none_or(|(_, highest_elevation)| elevation > highest_elevation)
            {
                highest = Some((position, elevation));
            }
        }
    }

    highest.map(|(position, _)| position)
}

/// Advances a meandering guide toward the ocean, adjusting it toward nearby
/// low terrain. Progress is measured along the drainage axis rather than from
/// the map center, so bends can run sideways or locally back inland. The guide
/// remains monotone along its axis, preventing loops even through flat basins.
/// Stop at existing water so tributaries join channels instead of crossing them.
fn trace_river_path(world: &PhysicalWorld, source: IVec2, island_center: Vec2) -> Vec<IVec2> {
    let outward = (source.as_vec2() - island_center)
        .try_normalize()
        .unwrap_or(Vec2::X);
    let lateral = Vec2::new(-outward.y, outward.x);
    let phase = white_noise_2d(source.x + 503, source.y - 211) * std::f32::consts::TAU;
    let variation = white_noise_2d(source.x - 97, source.y + 719);
    let amplitude = RIVER_MEANDER_AMPLITUDE + 16.0 * variation;
    let wavelength = RIVER_MEANDER_WAVELENGTH + 40.0 * variation;
    let wave = |distance: f32| {
        let phase_drift = 0.45 * (distance / 95.0 + phase * 1.7).sin();
        amplitude * (std::f32::consts::TAU * distance / wavelength + phase + phase_drift).sin()
            + 18.0 * (distance / 115.0 + phase * 2.3).sin()
    };
    let initial_offset = wave(0.0);
    let mut valley_offset = 0.0_f32;
    let mut previous = source;
    let mut path = Vec::new();

    for sample in 0..MAX_RIVER_LENGTH_TILES {
        let distance = sample as f32 * RIVER_GUIDE_STEP;
        // Ease into the first bend so every channel starts at its actual source.
        let bend = wave(distance) - initial_offset * (-distance / 45.0).exp();
        let guide = source.as_vec2() + outward * distance + lateral * bend;
        if sample > 0 {
            let mut best = (valley_offset, f32::INFINITY);
            for offset in (-RIVER_VALLEY_SEARCH_RADIUS..=RIVER_VALLEY_SEARCH_RADIUS).step_by(4) {
                let offset = offset as f32;
                let position = (guide + lateral * offset).round().as_ivec2();
                if let Some(elevation) = world.get_elevation(position) {
                    // Prefer low ground without flattening bends or snapping
                    // between valleys on successive samples.
                    let cost = elevation
                        + 0.04 * offset * offset
                        + 0.08 * (offset - valley_offset).powi(2);
                    if cost < best.1 {
                        best = (offset, cost);
                    }
                }
            }
            valley_offset += (best.0 - valley_offset) * 0.15;
        }
        let next = (guide + lateral * valley_offset).round().as_ivec2();
        let delta = next - previous;
        let steps = delta.x.abs().max(delta.y.abs()).max(1);
        // Rasterize every segment so sharp bends never leave gaps in the water.
        for step in 0..=steps {
            let position = (previous.as_vec2() + delta.as_vec2() * step as f32 / steps as f32)
                .round()
                .as_ivec2();
            if path.last() == Some(&position) {
                continue;
            }
            if world
                .get_elevation(position)
                .is_none_or(|height| height <= SEA_LEVEL)
                || world.get_tile(position) == Some(TileType::Water)
                || path.len() >= MAX_RIVER_LENGTH_TILES
            {
                return path;
            }
            path.push(position);
        }
        previous = next;
    }

    path
}

/// Expands the channel from the source width to the mouth width, perpendicular
/// to the local flow direction. Widths are full channel widths, in tiles.
fn widen_river_path(path: &[IVec2], mouth_width: i32) -> HashSet<IVec2> {
    let mut tiles = HashSet::new();

    for (index, &position) in path.iter().enumerate() {
        let progress = if path.len() > 1 {
            index as f32 / (path.len() - 1) as f32
        } else {
            0.0
        };
        let width = (RIVER_SOURCE_WIDTH as f32
            + (mouth_width - RIVER_SOURCE_WIDTH) as f32 * progress)
            .round() as i32;
        let flow = match (path.get(index.wrapping_sub(1)), path.get(index + 1)) {
            (Some(previous), Some(next)) => *next - *previous,
            (Some(previous), None) => position - *previous,
            (None, Some(next)) => *next - position,
            (None, None) => IVec2::X,
        };
        let bank_direction = if flow.x.abs() >= flow.y.abs() {
            IVec2::Y
        } else {
            IVec2::X
        };

        for offset in -(width / 2)..(width - width / 2) {
            tiles.insert(position + bank_direction * offset);
        }
    }

    tiles
}

/// Paint the immediate non-water ring around a river. Sea-level banks are
/// sandy while inland banks are rocky, and vegetation is cleared from both.
fn paint_river_banks(world: &mut PhysicalWorld, river_tiles: &HashSet<IVec2>) {
    for &river_tile in river_tiles {
        for y in -1..=1 {
            for x in -1..=1 {
                let bank_tile = river_tile + IVec2::new(x, y);
                if river_tiles.contains(&bank_tile)
                    || world.get_tile(bank_tile) == Some(TileType::Water)
                {
                    continue;
                }
                let Some(elevation) = world.get_elevation(bank_tile) else {
                    continue;
                };

                let bank_type = if elevation <= RIVER_SAND_BANK_ELEVATION {
                    TileType::Sand
                } else {
                    TileType::Stone
                };
                world.set_tile(bank_tile, bank_type);
                world.remove_foliage(bank_tile);
            }
        }
    }
}

/// Place interactive props only after channels and banks are final, so carving
/// cannot leave berry bushes or torches standing in rivers or on cleared banks.
fn spawn_chunk_tile_entities(
    commands: &mut Commands,
    asset_server: &AssetServer,
    world: &PhysicalWorld,
    generated_entities: &mut GeneratedChunkEntities,
    current_day: u32,
    chunk_coord: IVec2,
) {
    if let Some(chunk) = world.iter_chunks().get(&chunk_coord) {
        for y in 0..CHUNK_SIZE_USIZE {
            for x in 0..CHUNK_SIZE_USIZE {
                if chunk.foliage[y][x].is_some()
                    || !matches!(
                        chunk.tiles[y][x],
                        TileType::Grass | TileType::LushGrass | TileType::Dirt
                    )
                    || !matches!(chunk.biome[y][x], BiomeType::Plains | BiomeType::Forest)
                {
                    continue;
                }
                let position = chunk_coord * CHUNK_SIZE as i32 + IVec2::new(x as i32, y as i32);
                let foliage_noise = white_noise_2d(position.x, position.y);
                let entity = if chunk.biome[y][x] == BiomeType::Forest
                    && chunk.tiles[y][x] == TileType::Grass
                    && foliage_noise > 0.79
                    && foliage_noise <= 0.80
                {
                    Some(spawn_torch(commands, position, false, asset_server))
                } else if white_noise_2d(position.x.wrapping_add(641), position.y.wrapping_sub(389))
                    > 0.97
                {
                    Some(spawn_wild_berry_bush(
                        commands,
                        position,
                        current_day,
                        asset_server,
                    ))
                } else {
                    None
                };
                if let Some(entity) = entity {
                    generated_entities
                        .entities
                        .entry(chunk_coord)
                        .or_default()
                        .push(entity);
                }
            }
        }
    }
}

/// Only prepare the lightweight layout during startup. The first rendered
/// frame shows an empty progress map before any expensive terrain work begins.
pub fn initialize_archipelago(
    mut commands: Commands,
    noise_functions: Res<WorldNoiseFunctions>,
    mut progress: ResMut<WorldGenerationProgress>,
) {
    let archipelago = Archipelago::new(noise_functions.seed());
    progress.total_rivers = archipelago.islands.iter().map(Island::river_count).sum();
    commands.insert_resource(archipelago);
}

/// Cooperatively generate a finite world in bounded batches so Bevy can draw
/// the loading map and handle F1/F2/F3 between batches. Rivers need the complete
/// terrain; props need final river banks; gameplay starts only after both passes.
pub fn advance_world_generation(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut world: ResMut<PhysicalWorld>,
    mut generated_entities: ResMut<GeneratedChunkEntities>,
    noise_functions: Res<WorldNoiseFunctions>,
    archipelago: Res<Archipelago>,
    day_cycle: Res<DayCycle>,
    mut progress: ResMut<WorldGenerationProgress>,
    budget: Res<GenerationFrameBudget>,
) {
    let started = std::time::Instant::now();
    match progress.phase {
        GenerationPhase::Preparing => {
            progress.phase = GenerationPhase::Terrain;
        }
        GenerationPhase::Terrain => {
            for _ in 0..budget.max_chunks.max(1) {
                if progress.generated_chunks == progress.total_chunks {
                    progress.phase = GenerationPhase::Rivers;
                    break;
                }
                let position = WorldGenerationProgress::chunk_position(progress.generated_chunks);
                generate_chunk(position, &mut world, &noise_functions, &archipelago);
                progress.generated_chunks += 1;
                if started.elapsed() >= budget.duration {
                    break;
                }
            }
        }
        GenerationPhase::Rivers => {
            // One entire river per frame is a small bounded unit of work, and
            // lets the UI report progress through the drainage pass too.
            if progress.carved_rivers == progress.total_rivers {
                progress.phase = GenerationPhase::Props;
            } else {
                let job = archipelago
                    .islands
                    .iter()
                    .flat_map(|island| (0..island.river_count()).map(move |index| (island, index)))
                    .nth(progress.carved_rivers);
                if let Some((island, index)) = job {
                    carve_island_river(&mut world, island, index);
                }
                progress.carved_rivers += 1;
            }
        }
        GenerationPhase::Props => {
            for _ in 0..budget.max_chunks.max(1) {
                if progress.populated_chunks == progress.total_chunks {
                    progress.phase = GenerationPhase::Ready;
                    info!(
                        "World ready: {} chunks and {} waterways",
                        progress.generated_chunks, progress.carved_rivers
                    );
                    break;
                }
                let position = WorldGenerationProgress::chunk_position(progress.populated_chunks);
                spawn_chunk_tile_entities(
                    &mut commands,
                    &asset_server,
                    &world,
                    &mut generated_entities,
                    day_cycle.day,
                    position,
                );
                progress.populated_chunks += 1;
                if started.elapsed() >= budget.duration {
                    break;
                }
            }
        }
        GenerationPhase::Ready => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_yields_between_batches_and_finishes_before_gameplay() {
        #[derive(Resource, Default)]
        struct GameplayTicks(usize);
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            crate::noise::NoisePlugin,
            super::super::WorldGenerationPlugin,
        ))
        .init_resource::<DayCycle>()
        .init_resource::<GameplayTicks>()
        .insert_resource(WorldGenerationProgress {
            total_chunks: 6,
            ..default()
        })
        .insert_resource(GenerationFrameBudget {
            max_chunks: 2,
            duration: std::time::Duration::from_secs(1),
        })
        .add_systems(
            Update,
            (|mut ticks: ResMut<GameplayTicks>| ticks.0 += 1).run_if(super::super::world_is_ready),
        );
        app.update();
        assert_eq!(
            app.world().resource::<WorldGenerationProgress>().phase,
            GenerationPhase::Terrain
        );
        assert!(
            app.world()
                .resource::<PhysicalWorld>()
                .iter_chunks()
                .is_empty(),
            "the first frame must reach the UI before terrain work"
        );
        let mut last_chunks = 0;
        let mut phases = Vec::new();
        for _ in 0..128 {
            app.update();
            let progress = app.world().resource::<WorldGenerationProgress>();
            assert!(progress.generated_chunks - last_chunks <= 2);
            last_chunks = progress.generated_chunks;
            if phases.last() != Some(&progress.phase) {
                phases.push(progress.phase);
            }
            if progress.is_ready() {
                break;
            }
            assert_eq!(
                app.world().resource::<GameplayTicks>().0,
                0,
                "gameplay ran before generation completed"
            );
        }
        let progress = app.world().resource::<WorldGenerationProgress>();
        assert!(progress.is_ready());
        assert_eq!(progress.generated_chunks, 6);
        assert_eq!(progress.populated_chunks, 6);
        assert_eq!(progress.carved_rivers, progress.total_rivers);
        assert_eq!(
            phases,
            vec![
                GenerationPhase::Terrain,
                GenerationPhase::Rivers,
                GenerationPhase::Props,
                GenerationPhase::Ready
            ]
        );
        app.update();
        assert!(app.world().resource::<GameplayTicks>().0 >= 1);
        let mut expected = PhysicalWorld::default();
        let noise = app.world().resource::<WorldNoiseFunctions>();
        let map = app.world().resource::<Archipelago>();
        for index in 0..6 {
            generate_chunk(
                WorldGenerationProgress::chunk_position(index),
                &mut expected,
                noise,
                map,
            );
        }
        carve_rivers(&mut expected, map);
        assert_eq!(
            app.world().resource::<PhysicalWorld>().iter_chunks(),
            expected.iter_chunks(),
            "batching must not change the generated terrain"
        );
    }

    #[test]
    fn rivers_meander_on_smooth_terrain_and_join_existing_channels() {
        // A perfectly smooth radial slope isolates routing from terrain noise.
        let mut world = PhysicalWorld::default();
        for chunk_y in -26..26 {
            for chunk_x in -26..26 {
                let mut chunk = Chunk {
                    elevation: [[0.0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                };
                for y in 0..CHUNK_SIZE_USIZE {
                    for x in 0..CHUNK_SIZE_USIZE {
                        let position = IVec2::new(
                            chunk_x * CHUNK_SIZE as i32 + x as i32,
                            chunk_y * CHUNK_SIZE as i32 + y as i32,
                        );
                        chunk.elevation[y][x] = 200.0 - position.as_vec2().length();
                        if chunk.elevation[y][x] <= SEA_LEVEL {
                            chunk.tiles[y][x] = TileType::Water;
                        }
                    }
                }
                world.insert_chunk(IVec2::new(chunk_x, chunk_y), chunk);
            }
        }
        let source = IVec2::new(40, 0);
        let path = trace_river_path(&world, source, Vec2::ZERO);
        assert_eq!(
            path,
            trace_river_path(&world, source, Vec2::ZERO),
            "routing must be deterministic"
        );
        let last = *path.last().unwrap();
        let length: f32 = path
            .windows(2)
            .map(|pair| pair[0].as_vec2().distance(pair[1].as_vec2()))
            .sum();
        assert!(
            length / source.as_vec2().distance(last.as_vec2()) >= 1.4,
            "a smooth map should still have winding rivers"
        );
        assert!(path.iter().any(|position| position.y > source.y + 20));
        assert!(path.iter().any(|position| position.y < source.y - 20));

        // Existing water retains its inland elevation, just like a carved river.
        let junction_index = path.len() / 2;
        world.set_tile(path[junction_index], TileType::Water);
        let tributary = trace_river_path(&world, source, Vec2::ZERO);
        assert_eq!(
            tributary,
            path[..junction_index],
            "a tributary should stop at the first channel it joins"
        );
    }

    #[test]
    fn complete_archipelago_has_mainlands_nearby_islets_and_local_rivers() {
        let noise = WorldNoiseFunctions::new(crate::noise::WORLD_SEED);
        let map = Archipelago::new(noise.seed());
        let mut world = PhysicalWorld::default();
        for y in WORLD_MIN_CHUNK..=WORLD_MAX_CHUNK {
            for x in WORLD_MIN_CHUNK..=WORLD_MAX_CHUNK {
                generate_chunk(IVec2::new(x, y), &mut world, &noise, &map);
            }
        }
        let side = super::super::WORLD_SIZE_TILES as usize;
        assert_eq!(
            world.iter_chunks().len() * CHUNK_SIZE_USIZE * CHUNK_SIZE_USIZE,
            side * side
        );
        let min = WORLD_MIN_CHUNK * CHUNK_SIZE as i32;
        let max = (WORLD_MAX_CHUNK + 1) * CHUNK_SIZE as i32 - 1;
        for coordinate in min..=max {
            for edge in [
                IVec2::new(coordinate, min),
                IVec2::new(coordinate, max),
                IVec2::new(min, coordinate),
                IVec2::new(max, coordinate),
            ] {
                assert_eq!(world.get_tile(edge), Some(TileType::Water));
            }
        }
        // Count actual connected landmasses at tile resolution, before rivers
        // can divide one island into several banks.
        let mut land = vec![false; side * side];
        let mut tundra_grass_tiles = 0;
        let mut dry_grass_tiles = 0;
        for (&coordinate, chunk) in world.iter_chunks() {
            for y in 0..CHUNK_SIZE_USIZE {
                for x in 0..CHUNK_SIZE_USIZE {
                    let px = (coordinate.x * CHUNK_SIZE as i32 + x as i32 - min) as usize;
                    let py = (coordinate.y * CHUNK_SIZE as i32 + y as i32 - min) as usize;
                    land[py * side + px] = chunk.tiles[y][x] != TileType::Water;
                    match chunk.tiles[y][x] {
                        TileType::TundraGrass => {
                            tundra_grass_tiles += 1;
                            assert!(matches!(
                                chunk.biome[y][x],
                                BiomeType::Tundra | BiomeType::Taiga
                            ));
                        }
                        TileType::DryGrass => {
                            dry_grass_tiles += 1;
                            assert!(matches!(
                                chunk.biome[y][x],
                                BiomeType::Desert | BiomeType::DryScrub
                            ));
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(
            tundra_grass_tiles > 0,
            "cold islands should generate blue-green grass"
        );
        assert!(
            dry_grass_tiles > 0,
            "arid islands should generate dry grass"
        );
        let land_count = land.iter().filter(|&&is_land| is_land).count();
        assert!(
            land_count as f32 / land.len() as f32 >= 0.32,
            "the archipelago should fill substantially more of the map"
        );
        eprintln!(
            "Generated land coverage: {:.1}%",
            land_count as f32 / land.len() as f32 * 100.0
        );
        let mut component_ids = vec![0usize; side * side];
        let mut islands = 0;
        let mut components = Vec::new();
        for start in 0..land.len() {
            if !land[start] {
                continue;
            }
            islands += 1;
            land[start] = false;
            let mut pending = vec![start];
            let mut component_size = 0;
            while let Some(index) = pending.pop() {
                component_size += 1;
                component_ids[index] = islands;
                let x = index % side;
                let y = index / side;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= side as i32 || ny >= side as i32 {
                            continue;
                        }
                        let next = ny as usize * side + nx as usize;
                        if land[next] {
                            land[next] = false;
                            pending.push(next);
                        }
                    }
                }
            }
            components.push((
                component_size,
                IVec2::new((start % side) as i32 + min, (start / side) as i32 + min),
            ));
        }
        // A biome region can have multiple land components. Its central
        // mainland must remain large and separate, with smaller islets nearby.
        let mut main_components = HashSet::new();
        for island in &map.islands {
            let center = island.center.floor().as_ivec2() - IVec2::splat(min);
            let component = component_ids[center.y as usize * side + center.x as usize];
            assert!(component > 0, "island center must be land");
            main_components.insert(component);
            let main_size = components[component - 1].0;
            let mut satellites = 0;
            for (index, &(size, position)) in components.iter().enumerate() {
                if index + 1 == component {
                    continue;
                }
                if map.sample(position, 0.0).0.seed == island.seed {
                    assert!(
                        size * 4 < main_size,
                        "satellites should be much smaller than their mainland"
                    );
                    assert!(position.as_vec2().distance(island.center) < island.land_extent());
                    satellites += 1;
                }
            }
            assert!(
                satellites >= 2,
                "region {} needs nearby islets: {components:?}",
                island.seed
            );
        }
        assert_eq!(
            main_components.len(),
            5,
            "biome mainlands should remain separate"
        );

        for island in &map.islands {
            let mut biomes = Vec::new();
            let radius = island.land_extent().ceil() as i32;
            for y in (-radius..=radius).step_by(4) {
                for x in (-radius..=radius).step_by(4) {
                    let position = island.center.as_ivec2() + IVec2::new(x, y);
                    if map.land_distance(island, position.as_vec2() + Vec2::splat(0.5)) <= 0.0 {
                        continue;
                    }
                    let biome = world.get_biome(position).unwrap();
                    if !matches!(biome, BiomeType::Ocean | BiomeType::Beach)
                        && !biomes.contains(&biome)
                    {
                        biomes.push(biome);
                    }
                }
            }
            let expected = match island.climate {
                IslandClimate::Temperate => vec![BiomeType::Forest, BiomeType::Plains],
                IslandClimate::Arid => vec![
                    BiomeType::Desert,
                    BiomeType::DryScrub,
                    BiomeType::ScorchedDesert,
                ],
                IslandClimate::Tundra => vec![BiomeType::Snow, BiomeType::Tundra, BiomeType::Taiga],
            };
            assert!(
                expected.iter().all(|biome| biomes.contains(biome)),
                "{:?}: {biomes:?}",
                island.climate
            );
            assert!(
                biomes.iter().all(|biome| expected.contains(biome)),
                "island climate leaked"
            );
            for index in 0..island.river_count() {
                let source = find_river_source(&world, island.river_candidate(index))
                    .expect("island highland source");
                let path = trace_river_path(&world, source, island.center);
                assert_eq!(path.first(), Some(&source));
                assert!(path.len() > 32, "river should cross its own island");
                assert_eq!(
                    path.iter().collect::<HashSet<_>>().len(),
                    path.len(),
                    "river loops"
                );
                assert!(
                    path.windows(2)
                        .all(|pair| (pair[1] - pair[0]).abs().max_element() == 1),
                    "river has gaps"
                );
                let last = *path.last().unwrap();
                assert!(
                    (-1..=1).any(|y| (-1..=1)
                        .any(|x| world.get_tile(last + IVec2::new(x, y)) == Some(TileType::Water))),
                    "river did not reach ocean"
                );
                // The outlet must be at this island's coast, including islands
                // far from the world origin (the former drainage reference).
                assert!(map.land_distance(island, last.as_vec2()) < 8.0);
            }
        }
        carve_rivers(&mut world, &map);
        for island in &map.islands {
            let mut river_tiles = 0;
            for (&coordinate, chunk) in world.iter_chunks() {
                for y in 0..CHUNK_SIZE_USIZE {
                    for x in 0..CHUNK_SIZE_USIZE {
                        if chunk.tiles[y][x] != TileType::Water
                            || chunk.elevation[y][x] <= SEA_LEVEL
                        {
                            continue;
                        }
                        let position =
                            coordinate * CHUNK_SIZE as i32 + IVec2::new(x as i32, y as i32);
                        if map.land_distance(island, position.as_vec2()) > 12.0 {
                            river_tiles += 1;
                            assert_eq!(chunk.foliage[y][x], None);
                        }
                    }
                }
            }
            assert!(river_tiles > 100, "every island has carved inland water");
        }
    }

    #[test]
    fn river_width_grows_to_the_configured_mouth_width() {
        for direction in [IVec2::X, IVec2::Y, IVec2::new(1, 1)] {
            let path: Vec<_> = (0..65).map(|step| direction * step).collect();
            let tiles = widen_river_path(&path, RIVER_MOUTH_WIDTH);
            let bank_direction = if direction.x.abs() >= direction.y.abs() {
                IVec2::Y
            } else {
                IVec2::X
            };

            for index in [0, 32, 64] {
                let position = path[index];
                let actual_width = (-RIVER_MOUTH_WIDTH..=RIVER_MOUTH_WIDTH)
                    .filter(|&offset| tiles.contains(&(position + bank_direction * offset)))
                    .count();
                let expected_width = (RIVER_SOURCE_WIDTH as f32
                    + (RIVER_MOUTH_WIDTH - RIVER_SOURCE_WIDTH) as f32 * index as f32 / 64.0)
                    .round() as usize;
                assert_eq!(
                    actual_width, expected_width,
                    "at step {index}, direction {direction}"
                );
            }
        }
    }
}
