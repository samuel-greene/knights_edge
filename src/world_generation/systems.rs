use super::archipelago::{Archipelago, Island, IslandClimate};
use super::elevation::ElevationSmoothing;
use crate::{
    noise::{WORLD_SEED, WorldNoiseFunctions, white_noise_2d},
    tile_entities::spawn_torch,
    world_generation::{
        BiomeType, CHUNK_SIZE, CHUNK_SIZE_USIZE, Chunk, FoliageType, GeneratedChunkEntities,
        GenerationFrameBudget, GenerationPhase, MAX_ELEVATION, PhysicalWorld, TileType,
        WORLD_MAX_CHUNK, WORLD_MIN_CHUNK, WORLD_SIZE_TILES, WorldGenerationMode,
        WorldGenerationProgress,
        templates::WorldTemplates,
    },
};
use bevy::prelude::*;
use fastnoise_lite::FastNoiseLite;
use std::collections::{HashMap, HashSet, VecDeque};

/// Elevation at the waterline. Tiles at or below this value become ocean.
pub const SEA_LEVEL: i32 = 0;
/// Height above sea level that remains sand beach before land biomes begin.
const BACK_SHORE: i32 = 2;
/// Highland thresholds follow the peak height as island terrain grows.
const SCORCHED_DESERT_ELEVATION: i32 = MAX_ELEVATION * 9 / 16;
const SNOW_ELEVATION: i32 = MAX_ELEVATION / 2;
/// Radius searched around each sampled source to find the highest nearby land tile.
const RIVER_SOURCE_SEARCH_RADIUS: i32 = 24;
/// Safety cap for a river path; the ocean ring is reached well before this limit.
const MAX_RIVER_LENGTH_TILES: usize = WORLD_SIZE_TILES as usize * 2;
/// Distance between terrain-guided channel samples, in tiles.
const RIVER_GUIDE_STEP: f32 = 2.0;
/// Lateral reach of broad meanders; each source varies this by up to 28 tiles.
const RIVER_MEANDER_AMPLITUDE: f32 = 70.0;
/// Distance along the drainage axis between bends, varied per source.
const RIVER_MEANDER_WAVELENGTH: f32 = 170.0;
/// Local valley search on either side of the meandering guide.
const RIVER_VALLEY_SEARCH_RADIUS: i32 = 24;
/// River width at its highland source, in tiles.
const RIVER_SOURCE_WIDTH: i32 = 1;
const RIVER_BANK_OFFSETS: [IVec2; 8] = [
    IVec2::new(-1, -1),
    IVec2::NEG_Y,
    IVec2::new(1, -1),
    IVec2::NEG_X,
    IVec2::X,
    IVec2::new(-1, 1),
    IVec2::Y,
    IVec2::ONE,
];

/// Saved centerline geometry lets each tributary reuse the downstream
/// route through bends and earlier confluences without tracing a new river.
#[derive(Clone, Copy)]
pub(super) struct RiverChannelNode {
    downstream: Option<IVec2>,
    direction: Vec2,
    width: i32,
}

fn chunk_has_land(chunk_coord: IVec2, archipelago: &Archipelago) -> bool {
    let center = (chunk_coord * CHUNK_SIZE as i32).as_vec2() + Vec2::splat(CHUNK_SIZE as f32 / 2.0);
    archipelago.islands.iter().any(|island| {
        let distance =
            ((island.center - center).abs() - Vec2::splat(CHUNK_SIZE as f32 / 2.0)).max(Vec2::ZERO);
        distance.length_squared() <= island.land_extent().powi(2)
    })
}

fn prepare_chunk_heights(
    chunk_coord: IVec2,
    world: &mut PhysicalWorld,
    noise: &WorldNoiseFunctions,
    archipelago: &Archipelago,
) {
    let detail = if chunk_has_land(chunk_coord, archipelago) {
        noise.gen_chunk_height_detail(chunk_coord)
    } else {
        [[0.0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE]
    };
    let mut elevation = [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
    for y in 0..CHUNK_SIZE_USIZE {
        for x in 0..CHUNK_SIZE_USIZE {
            let tile = chunk_coord * CHUNK_SIZE as i32 + IVec2::new(x as i32, y as i32);
            elevation[y][x] = archipelago.sample(tile, detail[y][x]).1;
        }
    }
    world.insert_chunk(
        chunk_coord,
        Chunk {
            elevation,
            tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
        },
    );
}

// Surface classification uses the final constrained elevations.
fn generate_chunk(
    chunk_coord: IVec2,
    world_data: &mut PhysicalWorld,
    noise_functions: &WorldNoiseFunctions,
    archipelago: &Archipelago,
) {
    let has_land = chunk_has_land(chunk_coord, archipelago);
    let empty = [[0.0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
    let height_data = world_data.iter_chunks()[&chunk_coord].elevation;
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

            let (island, _) = archipelago.sample(world_position, 0.0);
            let height_value = height_data[y][x];
            let moist_value = moist_data[y][x];
            let dirt_patch_value = dirt_patch_data[y][x];
            let dense_grass_patch_value = dense_grass_patch_data[y][x];
            let foliage_noise = white_noise_2d(world_position.x, world_position.y);

            // 1. Determine the Biome
            let biome = determine_biome(height_value, island.climate, moist_value);
            biome_data[y][x] = biome;

            // 2. Base Terrain & Foliage Generation based on Biome
            match biome {
                BiomeType::Ocean | BiomeType::River => {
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

            // Fill gaps around existing clumps and in lush clearings without
            // replacing the trees, flowers, or rocks already placed above.
            if matches!(biome, BiomeType::Plains | BiomeType::Forest)
                && matches!(tile_data[y][x], TileType::Grass | TileType::LushGrass)
                && foliage_data[y][x].is_none()
                && foliage_noise > 0.16
            {
                let patch_threshold = if biome == BiomeType::Forest {
                    0.60
                } else {
                    0.58
                };
                if dense_grass_patch_value > patch_threshold {
                    foliage_data[y][x] = Some(FoliageType::DenseGrass);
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

fn determine_biome(elevation: i32, climate: IslandClimate, moisture: f32) -> BiomeType {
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
            if elevation > SCORCHED_DESERT_ELEVATION && moisture < 0.48 {
                BiomeType::ScorchedDesert
            } else if moisture > 0.57 {
                BiomeType::DryScrub
            } else {
                BiomeType::Desert
            }
        }
        IslandClimate::Tundra => {
            if elevation > SNOW_ELEVATION || moisture < 0.38 {
                BiomeType::Snow
            } else if moisture > 0.55 {
                BiomeType::Taiga
            } else {
                BiomeType::Tundra
            }
        }
    }
}

/// Each island chooses its own highland sources and drainage directions.
#[cfg(test)]
fn carve_rivers(world: &mut PhysicalWorld, archipelago: &Archipelago) -> usize {
    let mut lakes = 0;
    for island in &archipelago.islands {
        for index in 0..island.river_count() {
            lakes += usize::from(carve_island_river(world, island, index));
        }
    }
    lakes
}

fn carve_island_river(world: &mut PhysicalWorld, island: &Island, index: usize) -> bool {
    if let Some(source) = find_river_source(world, island.river_candidate(index)) {
        let path = trace_river_path(world, source, island.center);
        carve_river_channel(world, &path, RIVER_SOURCE_WIDTH)
    } else {
        false
    }
}

/// Carve a constant full channel width in tiles; only confluences increase it.
pub(super) fn carve_river_channel(world: &mut PhysicalWorld, path: &[IVec2], width: i32) -> bool {
    let lake_index = lake_site(world, path);
    let mut formed_lake = false;
    let mut tiles = HashMap::new();
    let mut nodes = Vec::new();
    let mut tile_centers = HashMap::new();
    let mut receiving = None;
    let mut reached_water = false;
    for (index, &position) in path.iter().enumerate() {
        let (direction, bank) = river_cross_section(path, index);
        // A diagonal one-tile channel otherwise touches only at a corner.
        // Stitch it with a face-connected step so banks cannot pinch it shut.
        if index > 0 {
            let previous = path[index - 1];
            if previous.x != position.x && previous.y != position.y {
                let bridge = IVec2::new(previous.x, position.y);
                tiles.insert(bridge, direction);
                tile_centers.insert(bridge, previous);
                if world.get_tile(bridge) == Some(TileType::Water) {
                    receiving = river_center_at(world, bridge);
                    reached_water = true;
                    break;
                }
            }
        }
        if world.get_tile(position) != Some(TileType::Water) {
            nodes.push((position, direction, width));
        }
        let mut merged = false;
        for offset in -(width / 2)..(width - width / 2) {
            let tile = position + bank * offset;
            if world.get_tile(tile).is_some() {
                merged |= world.get_tile(tile) == Some(TileType::Water);
                receiving = receiving.or_else(|| river_center_at(world, tile));
                tiles.insert(tile, direction);
                tile_centers.insert(tile, position);
            }
        }
        // Stop the new branch at its first contact, preserving the existing
        // river's downstream direction instead of carving across it.
        if merged {
            reached_water = true;
            break;
        }
        if lake_index == Some(index) {
            let (lake, joins_water) = river_lake(world, path, index, direction);
            formed_lake = lake.len() >= 64;
            if joins_water {
                receiving = lake
                    .keys()
                    .filter_map(|tile| river_center_at(world, *tile))
                    .min_by_key(|center| {
                        ((position - *center).length_squared(), center.y, center.x)
                    });
            }
            for (tile, velocity) in lake {
                tiles.entry(tile).or_insert(velocity);
                tile_centers.entry(tile).or_insert(position);
            }
            if joins_water {
                reached_water = true;
                break;
            }
        }
    }
    // Tracing ends just before an occupied tile. A one-tile-wide channel can
    // therefore meet older water without its final cross-section overlapping it.
    if !reached_water {
        if let Some(&(position, direction, _)) = nodes.last() {
            let contact = (-1..=1)
                .flat_map(|y| (-1..=1).map(move |x| IVec2::new(x, y)))
                .filter(|offset| offset.as_vec2().dot(direction) > 0.0)
                .filter_map(|offset| {
                    river_center_at(world, position + offset).map(|center| (offset, center))
                })
                .max_by(|(a, _), (b, _)| {
                    a.as_vec2()
                        .normalize_or_zero()
                        .dot(direction)
                        .total_cmp(&b.as_vec2().normalize_or_zero().dot(direction))
                });
            if let Some((offset, center)) = contact {
                receiving = Some(center);
                if offset.x != 0 && offset.y != 0 {
                    let bridge = position + IVec2::new(0, offset.y);
                    tiles.entry(bridge).or_insert(direction);
                    tile_centers.entry(bridge).or_insert(position);
                }
            }
        }
    }
    for (position, direction) in &tiles {
        // Keep the receiving ocean or older river's biome at a confluence.
        // Newly flooded channels and lake basins become the river biome.
        if world.get_tile(*position) != Some(TileType::Water) {
            world.set_biome(*position, BiomeType::River);
        }
        world.set_tile(*position, TileType::Water);
        world.seed_river_flow(*position, *direction);
        world.remove_foliage(*position);
    }
    paint_river_banks(world, &tiles);
    for (index, &(position, direction, width)) in nodes.iter().enumerate() {
        world
            .river_channels
            .entry(position)
            .or_insert(RiverChannelNode {
                downstream: nodes.get(index + 1).map(|node| node.0).or(receiving),
                direction,
                width,
            });
    }
    let fallback = nodes.last().map(|node| node.0).or(receiving);
    for (tile, center) in tile_centers {
        if world.get_biome(tile) == Some(BiomeType::River) {
            if let Some(center) = world
                .river_channels
                .contains_key(&center)
                .then_some(center)
                .or(fallback)
            {
                world.river_channel_tiles.entry(tile).or_insert(center);
            }
        }
    }
    if let Some(center) = receiving {
        widen_downstream_channel(world, center, width);
    }
    formed_lake
}

fn river_center_at(world: &PhysicalWorld, tile: IVec2) -> Option<IVec2> {
    world
        .river_channel_tiles
        .get(&tile)
        .copied()
        .filter(|center| {
            world.river_channels.contains_key(center)
                && world.get_tile(*center) == Some(TileType::Water)
        })
}

/// Add the tributary's width along the recorded downstream route, including
/// earlier confluences. Existing water and lake currents retain their directions;
/// newly flooded banks inherit the route.
fn widen_downstream_channel(world: &mut PhysicalWorld, mut center: IVec2, added_width: i32) {
    let mut visited = HashSet::new();
    let mut widened = HashMap::new();
    while visited.insert(center) {
        let Some(mut node) = world.river_channels.get(&center).copied() else {
            break;
        };
        if world.get_tile(center) != Some(TileType::Water) {
            break;
        }
        let width = node.width + added_width;
        let bank = if node.direction.x.abs() >= node.direction.y.abs() {
            IVec2::Y
        } else {
            IVec2::X
        };
        for offset in -(width / 2)..(width - width / 2) {
            let tile = center + bank * offset;
            let Some(tile_type) = world.get_tile(tile) else {
                continue;
            };
            if tile_type == TileType::Water && world.get_biome(tile) == Some(BiomeType::Ocean) {
                continue;
            }
            if tile_type != TileType::Water {
                world.set_biome(tile, BiomeType::River);
                world.set_tile(tile, TileType::Water);
                world.seed_river_flow(tile, node.direction);
                world.remove_foliage(tile);
                world.river_channel_tiles.entry(tile).or_insert(center);
            }
            widened.insert(tile, node.direction);
        }
        node.width = width;
        world.river_channels.insert(center, node);
        let Some(next) = node.downstream else { break };
        center = next;
    }
    paint_river_banks(world, &widened);
}

/// Prefer broad, flatter stretches near an interior bend, rather than flooding
/// a steep bank or covering a river's source or outlet with a circular blob.
fn lake_site(world: &PhysicalWorld, path: &[IVec2]) -> Option<usize> {
    if path.len() < 128 {
        return None;
    }
    let source = path[0];
    if white_noise_2d(source.x + 809, source.y - 421) < 0.35 {
        return None;
    }
    let target = path.len() as f32 * (0.3 + 0.3 * white_noise_2d(source.x - 59, source.y + 617));
    (32..path.len() - 32).step_by(4).min_by(|&a, &b| {
        let cost = |index: usize| {
            let center = path[index];
            let height = world.get_elevation(center).unwrap_or(0);
            let variation: i32 = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                .into_iter()
                .map(|offset| {
                    (world.get_elevation(center + offset * 8).unwrap_or(height) - height).abs()
                })
                .sum();
            let incoming = (center - path[index - 8]).as_vec2().normalize_or_zero();
            let outgoing = (path[index + 8] - center).as_vec2().normalize_or_zero();
            variation as f32 * 4.0 + (index as f32 - target).abs() * 0.02
                - (1.0 - incoming.dot(outgoing)) * 3.0
        };
        cost(a).total_cmp(&cost(b))
    })
}

/// Flood only connected, near-level cells inside an irregular, flow-aligned
/// basin. Encountering older water creates a confluence and ends this branch.
fn river_lake(
    world: &PhysicalWorld,
    path: &[IVec2],
    index: usize,
    direction: Vec2,
) -> (HashMap<IVec2, Vec2>, bool) {
    let center = path[index];
    let height = world.get_elevation(center).unwrap_or(0);
    let random = white_noise_2d(center.x + 293, center.y - 719);
    let along_radius = 12.0 + random * 12.0;
    let across_radius = 8.0 + white_noise_2d(center.x - 337, center.y + 191) * 10.0;
    let phase = random * std::f32::consts::TAU;
    let perpendicular = Vec2::new(-direction.y, direction.x);
    let mut queue = VecDeque::from([center]);
    let mut visited = HashSet::new();
    let mut cells = Vec::new();
    let mut contacts = Vec::new();
    while let Some(tile) = queue.pop_front() {
        if !visited.insert(tile) {
            continue;
        }
        let delta = (tile - center).as_vec2();
        let local = Vec2::new(
            delta.dot(direction) / along_radius,
            delta.dot(perpendicular) / across_radius,
        );
        let angle = local.y.atan2(local.x);
        let shoreline =
            1.0 + 0.12 * (angle * 3.0 + phase).sin() + 0.08 * (angle * 5.0 - phase).sin();
        if local.length() > shoreline {
            continue;
        }
        let Some(tile_height) = world.get_elevation(tile) else {
            continue;
        };
        if world.get_tile(tile) == Some(TileType::Water) {
            cells.push(tile);
            contacts.push(tile);
            continue; // Merge into older water; do not flood through its channel.
        }
        if tile_height <= SEA_LEVEL || (tile_height - height).abs() > 1 {
            continue;
        }
        cells.push(tile);
        for offset in [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y] {
            queue.push_back(tile + offset);
        }
    }
    let joins_water = !contacts.is_empty();
    let outlet = contacts
        .into_iter()
        .min_by_key(|tile| (world.get_elevation(*tile).unwrap_or(height), tile.y, tile.x))
        .or_else(|| {
            path[index..]
                .iter()
                .copied()
                .find(|tile| tile.as_vec2().distance(center.as_vec2()) > along_radius + 6.0)
        })
        .unwrap_or(*path.last().unwrap());
    let lake = cells
        .into_iter()
        .map(|tile| {
            let toward_outlet = (outlet - tile).as_vec2().normalize_or_zero();
            (
                tile,
                (direction * 0.35 + toward_outlet * 0.65).normalize_or_zero(),
            )
        })
        .collect();
    (lake, joins_water)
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
    let amplitude = RIVER_MEANDER_AMPLITUDE + 28.0 * variation;
    let wavelength = RIVER_MEANDER_WAVELENGTH + 60.0 * variation;
    let wave = |distance: f32| {
        let phase_drift = 0.45 * (distance / 95.0 + phase * 1.7).sin();
        amplitude * (std::f32::consts::TAU * distance / wavelength + phase + phase_drift).sin()
            + 28.0 * (distance / 135.0 + phase * 2.3).sin()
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
                    let cost = elevation as f32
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

/// Orient the channel perpendicular to the local flow direction.
fn river_cross_section(path: &[IVec2], index: usize) -> (Vec2, IVec2) {
    let position = path[index];
    let flow = match (path.get(index.wrapping_sub(1)), path.get(index + 1)) {
        (Some(previous), Some(next)) => *next - *previous,
        (Some(previous), None) => position - *previous,
        (None, Some(next)) => *next - position,
        (None, None) => IVec2::X,
    };
    let bank = if flow.x.abs() >= flow.y.abs() {
        IVec2::Y
    } else {
        IVec2::X
    };
    (flow.as_vec2().normalize_or_zero(), bank)
}

/// Clear foliage from the riverbanks and paint them in patches of stone and grass.
pub(super) fn paint_river_banks(world: &mut PhysicalWorld, river_tiles: &HashMap<IVec2, Vec2>) {
    let mut bank_noise = FastNoiseLite::with_seed(WORLD_SEED);
    bank_noise.set_frequency(Some(0.18));
    for &river_tile in river_tiles.keys() {
        if world.get_biome(river_tile) != Some(BiomeType::River) {
            continue;
        }
        for offset in RIVER_BANK_OFFSETS {
            let bank_tile = river_tile + offset;
            if matches!(world.get_tile(bank_tile), None | Some(TileType::Water)) {
                continue;
            }
            let bank_type = if bank_noise.get_noise_2d(bank_tile.x as f32, bank_tile.y as f32) > 0.0 {
                TileType::Stone
            } else {
                TileType::Grass
            };
            world.set_tile(bank_tile, bank_type);
            world.remove_foliage(bank_tile);
        }
    }
}

/// Populate final terrain after river carving and template placement.
fn populate_chunk(
    commands: &mut Commands,
    asset_server: &AssetServer,
    world: &mut PhysicalWorld,
    generated_entities: &mut GeneratedChunkEntities,
    chunk_coord: IVec2,
) {
    if let Some(chunk) = world.chunks.get_mut(&chunk_coord) {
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
                if world.placed_templates.contains_key(&position) {
                    continue;
                }
                let foliage_noise = white_noise_2d(position.x, position.y);
                let should_spawn_torch = chunk.biome[y][x] == BiomeType::Forest
                    && chunk.tiles[y][x] == TileType::Grass
                    && foliage_noise > 0.79
                    && foliage_noise <= 0.80;
                if !should_spawn_torch
                    && white_noise_2d(position.x.wrapping_add(641), position.y.wrapping_sub(389))
                        <= 0.92
                {
                    continue;
                }
                if RIVER_BANK_OFFSETS
                    .into_iter()
                    .any(|offset| world.river_flow.contains_key(&(position + offset)))
                {
                    continue;
                }
                if should_spawn_torch {
                    let torch = spawn_torch(commands, position, false, asset_server);
                    generated_entities.entities.entry(chunk_coord).or_default().push(torch);
                } else {
                    chunk.foliage[y][x] = Some(FoliageType::BerryBush);
                }
            }
        }
    }
}

/// Prepare the selected world during startup. Expensive
/// archipelago generation remains batched after the loading UI can draw.
pub fn initialize_world(
    mut commands: Commands,
    noise_functions: Res<WorldNoiseFunctions>,
    mut progress: ResMut<WorldGenerationProgress>,
    mode: Res<WorldGenerationMode>,
    mut world: ResMut<PhysicalWorld>,
) {
    if *mode == WorldGenerationMode::Ocean {
        world.ocean_canvas = true;
        let chunks = (mode.chunks_per_axis() as usize).pow(2);
        *progress = WorldGenerationProgress {
            phase: GenerationPhase::Ready,
            prepared_chunks: chunks,
            generated_chunks: chunks,
            total_chunks: chunks,
            flow_chunks: chunks,
            populated_chunks: chunks,
            ..default()
        };
        info!("Ocean editor world: {WORLD_SIZE_TILES} × {WORLD_SIZE_TILES} tiles");
        return;
    }
    let archipelago = Archipelago::new(noise_functions.seed());
    progress.total_rivers = archipelago.islands.iter().map(Island::river_count).sum();
    if *mode == WorldGenerationMode::Debug {
        super::tiny_world::generate(&mut world);
        let chunks = (mode.chunks_per_axis() as usize).pow(2);
        *progress = WorldGenerationProgress {
            phase: GenerationPhase::WaterFlow,
            prepared_chunks: chunks,
            generated_chunks: chunks,
            total_chunks: chunks,
            carved_rivers: 1,
            total_rivers: 1,
            ..default()
        };
        info!(
            "Debug world: {}×{} tiles, all biomes, river, lake, and ocean",
            super::tiny_world::SIZE_TILES,
            super::tiny_world::SIZE_TILES
        );
    }
    commands.insert_resource(archipelago);
}

/// Cooperatively generate a finite world in bounded batches so Bevy can draw
/// the loading map and handle F1/F2/F3 between batches. Constrain heights before
/// classifying terrain, then carve rivers and place props before gameplay.
pub fn advance_world_generation(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut world: ResMut<PhysicalWorld>,
    mut generated_entities: ResMut<GeneratedChunkEntities>,
    noise_functions: Res<WorldNoiseFunctions>,
    archipelago: Res<Archipelago>,
    mut progress: ResMut<WorldGenerationProgress>,
    budget: Res<GenerationFrameBudget>,
    smoothing: Option<ResMut<ElevationSmoothing>>,
    mode: Res<WorldGenerationMode>,
    templates: Res<WorldTemplates>,
    mut template_region: Local<usize>,
) {
    let started = std::time::Instant::now();
    match progress.phase {
        GenerationPhase::Preparing => {
            progress.phase = GenerationPhase::Heights;
        }
        GenerationPhase::Heights => {
            for _ in 0..budget.max_chunks.max(1) {
                if progress.prepared_chunks == progress.total_chunks {
                    commands.insert_resource(ElevationSmoothing::new(&world));
                    progress.phase = GenerationPhase::Smoothing;
                    break;
                }
                let position = mode.chunk_position(progress.prepared_chunks);
                prepare_chunk_heights(position, &mut world, &noise_functions, &archipelago);
                progress.prepared_chunks += 1;
                if started.elapsed() >= budget.duration {
                    break;
                }
            }
        }
        GenerationPhase::Smoothing => {
            let mut smoothing = smoothing.expect("height preparation initializes smoothing");
            for _ in 0..budget.max_chunks.max(1) {
                if smoothing.advance_row(&mut world) {
                    commands.remove_resource::<ElevationSmoothing>();
                    progress.phase = GenerationPhase::Terrain;
                    break;
                }
                if started.elapsed() >= budget.duration {
                    break;
                }
            }
        }
        GenerationPhase::Terrain => {
            for _ in 0..budget.max_chunks.max(1) {
                if progress.generated_chunks == progress.total_chunks {
                    progress.phase = GenerationPhase::Rivers;
                    break;
                }
                let position = mode.chunk_position(progress.generated_chunks);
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
                progress.phase = GenerationPhase::WaterFlow;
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
        GenerationPhase::WaterFlow => {
            for _ in 0..budget.max_chunks.max(1) {
                if progress.flow_chunks == progress.total_chunks {
                    if !templates.place_region(
                        &mut world,
                        *mode,
                        noise_functions.seed(),
                        *template_region,
                    ) {
                        progress.phase = GenerationPhase::Props;
                        break;
                    }
                    *template_region += 1;
                } else {
                    let position = mode.chunk_position(progress.flow_chunks);
                    world.generate_water_flow_chunk(position);
                    progress.flow_chunks += 1;
                }
                if started.elapsed() >= budget.duration {
                    break;
                }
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
                let position = mode.chunk_position(progress.populated_chunks);
                populate_chunk(
                    &mut commands,
                    &asset_server,
                    &mut world,
                    &mut generated_entities,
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
    use crate::daycycle::DayCycle;

    fn flat_river_world() -> PhysicalWorld {
        let mut world = PhysicalWorld::default();
        for y in -5..=5 {
            for x in -10..=14 {
                world.insert_chunk(
                    IVec2::new(x, y),
                    Chunk {
                        elevation: [[10; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        foliage: [[Some(FoliageType::TallGrass); CHUNK_SIZE_USIZE];
                            CHUNK_SIZE_USIZE],
                        biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    },
                );
            }
        }
        world
    }

    #[test]
    fn river_banks_split_between_stone_and_grass() {
        let mut world = flat_river_world();
        let path: Vec<_> = (-60..=60).map(|x| IVec2::new(x, 0)).collect();
        carve_river_channel(&mut world, &path, RIVER_SOURCE_WIDTH);

        let mut stone_count = 0;
        let mut grass_count = 0;
        for bank in path
            .into_iter()
            .flat_map(|tile| [tile + IVec2::Y, tile - IVec2::Y])
        {
            match world.get_tile(bank) {
                Some(TileType::Stone) => stone_count += 1,
                Some(TileType::Grass) => grass_count += 1,
                other => panic!("unexpected riverbank tile at {bank}: {other:?}"),
            }
            assert_eq!(world.get_foliage(bank), None);
        }
        let stone_percent = 100.0 * stone_count as f32 / (stone_count + grass_count) as f32;
        assert!((40.0..=60.0).contains(&stone_percent), "stone coverage was {stone_percent:.1}%");
    }

    #[test]
    fn river_and_lake_biomes_preserve_ocean_at_their_outlet() {
        let mut world = flat_river_world();
        let source_x = (-64..=-40)
            .find(|x| white_noise_2d(x + 809, -421) >= 0.35)
            .unwrap();
        let path: Vec<_> = (source_x..=96).map(|x| IVec2::new(x, 0)).collect();
        for y in -5..=5 {
            let ocean = IVec2::new(96, y);
            world.set_tile(ocean, TileType::Water);
            world.set_biome(ocean, BiomeType::Ocean);
        }
        let beach = IVec2::new(97, 0);
        world.set_tile(beach, TileType::Sand);
        world.set_biome(beach, BiomeType::Beach);
        assert!(carve_river_channel(&mut world, &path, 3));
        assert_eq!(world.get_tile(beach), Some(TileType::Sand));
        assert!(
            world.river_flow.keys().any(|tile| tile.y.abs() > 5),
            "the test must include a lake basin wider than the channel"
        );
        for &tile in world.river_flow.keys() {
            assert_eq!(world.get_tile(tile), Some(TileType::Water));
            assert_eq!(
                world.get_biome(tile),
                Some(if tile.x == 96 {
                    BiomeType::Ocean
                } else {
                    BiomeType::River
                }),
                "water biome at {tile:?}"
            );
        }
        for y in -5..=5 {
            assert_eq!(world.get_biome(IVec2::new(96, y)), Some(BiomeType::Ocean));
        }
        assert_eq!(world.get_biome(path[0]), Some(BiomeType::River));
        assert_eq!(
            world.get_biome(path[0] + IVec2::Y * 2),
            Some(BiomeType::Plains),
            "banks retain their land biome"
        );
    }

    #[test]
    fn traced_endpoints_connect_face_to_face_with_diagonal_receivers() {
        let mut world = flat_river_world();
        let main: Vec<_> = (0..=12).map(|y| IVec2::new(10, y)).collect();
        carve_river_channel(&mut world, &main, 1);
        let branch: Vec<_> = (0..=9).map(|x| IVec2::new(x, -1)).collect();
        carve_river_channel(&mut world, &branch, 1);
        assert_eq!(world.get_tile(IVec2::new(9, 0)), Some(TileType::Water));
        assert_eq!(world.river_channels[&IVec2::new(10, 6)].width, 2);
        assert_eq!(world.river_channels[&IVec2::new(5, -1)].width, 1);
    }

    #[test]
    fn wider_tributaries_follow_the_receiving_bends_without_widening_upstream() {
        let mut world = flat_river_world();
        let main: Vec<_> = (-30..=20)
            .map(|x| IVec2::new(x, 0))
            .chain((1..=25).map(|y| IVec2::new(20, y)))
            .collect();
        let ocean = IVec2::new(23, 25);
        world.set_tile(ocean, TileType::Water);
        world.set_biome(ocean, BiomeType::Ocean);
        carve_river_channel(&mut world, &main, 2);
        let old_flow = world.river_flow.clone();
        let branch: Vec<_> = (-32..=0).map(|y| IVec2::new(0, y)).collect();
        carve_river_channel(&mut world, &branch, 8);
        assert_eq!(world.river_channels[&IVec2::new(-20, 0)].width, 2);
        assert_eq!(world.river_channels[&IVec2::new(0, -20)].width, 8);
        assert_eq!(world.river_channels[&IVec2::new(10, 0)].width, 10);
        assert_eq!(world.river_channels[&IVec2::new(20, 16)].width, 10);
        assert_eq!(world.get_tile(IVec2::new(10, 4)), Some(TileType::Water));
        assert_ne!(world.get_tile(IVec2::new(10, 5)), Some(TileType::Water));
        for tile in [IVec2::new(10, 3), IVec2::new(23, 16)] {
            assert_eq!(
                world.get_tile(tile),
                Some(TileType::Water),
                "downstream {tile:?}"
            );
            assert_eq!(world.get_biome(tile), Some(BiomeType::River));
            assert_eq!(world.get_foliage(tile), None);
        }
        assert_ne!(world.get_tile(IVec2::new(-20, 2)), Some(TileType::Water));
        assert_eq!(world.get_tile(IVec2::new(0, 10)), Some(TileType::Grass));
        for (tile, velocity) in old_flow {
            assert_eq!(world.river_flow[&tile], velocity, "current at {tile:?}");
        }
        assert_eq!(world.get_biome(ocean), Some(BiomeType::Ocean));
    }

    #[test]
    fn wider_tributaries_continue_through_previously_merged_channels() {
        let mut world = flat_river_world();
        let main: Vec<_> = (-24..=24).map(|y| IVec2::new(40, y)).collect();
        carve_river_channel(&mut world, &main, 3);
        let small: Vec<_> = (-24..=40).map(|x| IVec2::new(x, 0)).collect();
        carve_river_channel(&mut world, &small, 2);
        assert_eq!(world.river_channels[&IVec2::new(40, 16)].width, 5);
        let branch: Vec<_> = (-32..=0).map(|y| IVec2::new(0, y)).collect();
        carve_river_channel(&mut world, &branch, 8);
        assert_eq!(world.river_channels[&IVec2::new(-20, 0)].width, 2);
        assert_eq!(world.river_channels[&IVec2::new(20, 0)].width, 10);
        assert_eq!(world.river_channels[&IVec2::new(40, -16)].width, 3);
        assert_eq!(world.river_channels[&IVec2::new(40, 16)].width, 13);
        assert_eq!(world.get_tile(IVec2::new(46, 16)), Some(TileType::Water));
        assert_ne!(world.get_tile(IVec2::new(47, 16)), Some(TileType::Water));
        assert_eq!(world.get_tile(IVec2::new(20, 3)), Some(TileType::Water));
        assert_eq!(world.get_tile(IVec2::new(43, 16)), Some(TileType::Water));
        assert_ne!(world.get_tile(IVec2::new(43, -16)), Some(TileType::Water));
        assert_eq!(world.river_flow[&IVec2::new(40, 16)], Vec2::Y);
        let widened: HashSet<_> = world.river_flow.keys().copied().collect();
        let smaller: Vec<_> = (0..=30).rev().map(|y| IVec2::new(10, y)).collect();
        carve_river_channel(&mut world, &smaller, 2);
        assert_eq!(world.river_channels[&IVec2::new(0, 0)].width, 10);
        assert_eq!(world.river_channels[&IVec2::new(20, 0)].width, 12);
        assert_eq!(world.river_channels[&IVec2::new(40, 16)].width, 15);
        assert!(
            widened
                .into_iter()
                .all(|tile| world.get_tile(tile) == Some(TileType::Water))
        );
    }

    #[test]
    fn widened_channels_merge_without_carving_past_the_old_river() {
        for parallel in [false, true] {
            let mut world = flat_river_world();
            let main: Vec<_> = (-24..=24).map(|x| IVec2::new(x, 0)).collect();
            carve_river_channel(&mut world, &main, 3);
            let branch: Vec<_> = if parallel {
                (-20..=20).map(|x| IVec2::new(x, 3)).collect()
            } else {
                (-24..=24).map(|y| IVec2::new(0, y)).collect()
            };
            carve_river_channel(&mut world, &branch, if parallel { 8 } else { 3 });
            let beyond = if parallel {
                IVec2::new(20, 3)
            } else {
                IVec2::new(0, 8)
            };
            assert!(
                !world.river_channels.contains_key(&beyond),
                "the tributary must not continue past its junction"
            );
            if !parallel {
                assert_eq!(world.get_tile(beyond), Some(TileType::Grass));
            }
            assert_eq!(
                world.river_flow[&IVec2::ZERO],
                Vec2::X,
                "the receiving channel keeps its downstream flow"
            );
            assert_eq!(world.get_tile(branch[0]), Some(TileType::Water));
            assert_eq!(world.get_biome(branch[0]), Some(BiomeType::River));
            assert_eq!(world.get_biome(IVec2::ZERO), Some(BiomeType::River));
            assert_eq!(
                world.river_channels[&IVec2::new(20, 0)].width,
                if parallel { 11 } else { 6 }
            );
        }
    }

    #[test]
    fn lake_basins_are_connected_and_stop_at_existing_water() {
        let mut world = flat_river_world();
        let path: Vec<_> = (-64..=96).map(|x| IVec2::new(x, 0)).collect();
        let (lake, merges) = river_lake(&world, &path, 80, Vec2::X);
        assert!(!merges);
        assert!(
            lake.len() > 200,
            "a lake should be wider than a normal channel"
        );
        let center = path[80];
        let mut connected = HashSet::from([center]);
        let mut queue = VecDeque::from([center]);
        while let Some(tile) = queue.pop_front() {
            for offset in [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y] {
                let next = tile + offset;
                if lake.contains_key(&next) && connected.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        assert_eq!(
            connected.len(),
            lake.len(),
            "lake water must stay connected to the river"
        );
        assert!(
            lake.values()
                .all(|velocity| velocity.is_finite() && velocity.x > 0.0)
        );
        let main: Vec<_> = (-30..=30).map(|y| IVec2::new(20, y)).collect();
        carve_river_channel(&mut world, &main, 3);
        let (joining, merges) = river_lake(&world, &path, 80, Vec2::X);
        assert!(merges);
        assert!(
            joining.keys().all(|tile| tile.x <= 20),
            "a lake must join the older channel rather than flood through it"
        );
    }

    #[test]
    fn diagonal_headwaters_have_face_connected_water() {
        let mut world = flat_river_world();
        let path: Vec<_> = (-5..=5).map(|step| IVec2::splat(step)).collect();
        carve_river_channel(&mut world, &path, 1);
        for pair in path.windows(2) {
            assert_eq!(
                world.get_tile(IVec2::new(pair[0].x, pair[1].y)),
                Some(TileType::Water)
            );
        }
    }

    #[test]
    fn lake_confluences_end_the_new_branch_and_keep_the_old_current() {
        let mut world = flat_river_world();
        let source_x = (-64..0)
            .find(|x| white_noise_2d(x + 809, -421) >= 0.35)
            .unwrap();
        let path: Vec<_> = (source_x..=96).map(|x| IVec2::new(x, 0)).collect();
        let site = lake_site(&world, &path).expect("the fixture should create a lake");
        let receiving_x = path[site].x + 5;
        let receiving: Vec<_> = (-30..=30).map(|y| IVec2::new(receiving_x, y)).collect();
        carve_river_channel(&mut world, &receiving, 3);
        carve_river_channel(&mut world, &path, 3);
        assert_eq!(
            world.get_tile(*path.last().unwrap()),
            Some(TileType::Grass),
            "the new branch must end at its lake confluence"
        );
        assert_eq!(world.river_flow[&IVec2::new(receiving_x, 0)], Vec2::Y);
        assert!(
            world
                .river_flow
                .keys()
                .any(|tile| (tile.x - path[site].x).abs() < 10 && tile.y.abs() > 5),
            "the confluence should contain a broad lake basin"
        );
    }

    fn smooth_heights_and_count_changes(world: &mut PhysicalWorld) -> usize {
        let original: std::collections::HashMap<_, _> = world
            .iter_chunks()
            .iter()
            .map(|(&position, chunk)| (position, chunk.elevation))
            .collect();
        let mut smoothing = ElevationSmoothing::new(world);
        while !smoothing.advance_row(world) {}
        let mut changed = 0;
        for (position, chunk) in world.iter_chunks() {
            for y in 0..CHUNK_SIZE_USIZE {
                for x in 0..CHUNK_SIZE_USIZE {
                    changed += usize::from(chunk.elevation[y][x] != original[position][y][x]);
                }
            }
        }
        changed
    }

    #[test]
    fn gentle_heightfields_need_only_minor_slope_corrections() {
        for seed in [crate::noise::WORLD_SEED, 17] {
            let noise = WorldNoiseFunctions::new(seed);
            let map = Archipelago::new(seed);
            let mut world = PhysicalWorld::default();
            // A continuous band crosses inland hills, coasts, and deep ocean,
            // including chunk boundaries on both sides of the origin.
            for y in -4..4 {
                for x in WORLD_MIN_CHUNK..=WORLD_MAX_CHUNK {
                    prepare_chunk_heights(IVec2::new(x, y), &mut world, &noise, &map);
                }
            }
            let changed = smooth_heights_and_count_changes(&mut world);
            let tiles = world.iter_chunks().len() * CHUNK_SIZE_USIZE * CHUNK_SIZE_USIZE;
            let fraction = changed as f32 / tiles as f32;
            eprintln!(
                "seed {seed}: limiter changed {changed}/{tiles} tiles ({:.3}%)",
                fraction * 100.0
            );
            assert!(
                fraction < 0.01,
                "the limiter is reshaping the heightfield: {fraction:.3}"
            );
        }
    }

    #[test]
    fn tiny_world_pipeline_finishes_with_flow_and_props_on_its_own_bounds() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            crate::noise::NoisePlugin,
            super::super::WorldGenerationPlugin,
        ))
        .insert_resource(WorldGenerationMode::Debug)
        .init_asset::<Image>()
        .init_resource::<DayCycle>();
        for _ in 0..64 {
            app.update();
            if app.world().resource::<WorldGenerationProgress>().is_ready() {
                break;
            }
        }
        let progress = app.world().resource::<WorldGenerationProgress>();
        assert!(progress.is_ready());
        assert_eq!(progress.total_chunks, 256);
        assert_eq!(progress.prepared_chunks, 256);
        assert_eq!(progress.generated_chunks, 256);
        assert_eq!(progress.flow_chunks, 256);
        assert_eq!(progress.populated_chunks, 256);
        assert_eq!(progress.carved_rivers, 1);
        let world = app.world().resource::<PhysicalWorld>();
        assert_eq!(world.iter_chunks().len(), 256);
        assert!(world.corner_flows.len() > 32);
        assert!(
            world
                .corner_flows
                .keys()
                .all(|chunk| (-8..=7).contains(&chunk.x) && (-8..=7).contains(&chunk.y))
        );
        assert!(world.iter_chunks().values().any(|chunk| chunk
            .foliage.iter().flatten().any(|foliage| *foliage == Some(FoliageType::BerryBush))));
    }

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
            GenerationPhase::Heights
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
                GenerationPhase::Heights,
                GenerationPhase::Smoothing,
                GenerationPhase::Terrain,
                GenerationPhase::Rivers,
                GenerationPhase::WaterFlow,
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
            prepare_chunk_heights(
                WorldGenerationProgress::chunk_position(index),
                &mut expected,
                noise,
                map,
            );
        }
        let mut smoothing = ElevationSmoothing::new(&expected);
        while !smoothing.advance_row(&mut expected) {}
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
                    elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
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
                        chunk.elevation[y][x] =
                            (200.0 - position.as_vec2().length()).round() as i32;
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
                prepare_chunk_heights(IVec2::new(x, y), &mut world, &noise, &map);
            }
        }
        let changed = smooth_heights_and_count_changes(&mut world);
        let tiles = world.iter_chunks().len() * CHUNK_SIZE_USIZE * CHUNK_SIZE_USIZE;
        let peak = world
            .iter_chunks()
            .values()
            .flat_map(|chunk| chunk.elevation.iter().flatten())
            .copied()
            .max()
            .unwrap();
        eprintln!("world peak: {peak}");
        assert!(
            (120..=128).contains(&peak),
            "enlarged islands should peak near 128, got {peak}"
        );
        eprintln!(
            "full world: limiter changed {changed}/{tiles} tiles ({:.3}%)",
            changed as f32 / tiles as f32 * 100.0
        );
        assert!(
            changed * 100 < tiles,
            "the limiter must preserve the generated contours"
        );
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
                    let position = coordinate * CHUNK_SIZE as i32 + IVec2::new(x as i32, y as i32);
                    for offset in [IVec2::X, IVec2::Y, IVec2::ONE, IVec2::new(-1, 1)] {
                        if let Some(neighbor) = world.get_elevation(position + offset) {
                            assert!(
                                chunk.elevation[y][x].abs_diff(neighbor) <= 1,
                                "height jump at {position:?} toward {offset:?}"
                            );
                        }
                    }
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
            land_count as f32 / land.len() as f32 >= 0.45,
            "enlarged islands should exceed the previous 39.4% land coverage"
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
                // Scorched desert requires highlands that narrow islands may lack.
                expected
                    .iter()
                    .filter(|&&biome| biome != BiomeType::ScorchedDesert)
                    .all(|biome| biomes.contains(biome)),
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
                // Contact with water is checked above. The noise-shaped land
                // field is not a Euclidean distance, so check the outlet's
                // island ownership rather than using it as a proximity bound.
                assert_eq!(
                    map.sample(last, 0.0).0.seed,
                    island.seed,
                    "river must reach its own island's coast"
                );
            }
        }
        let lakes = carve_rivers(&mut world, &map);
        eprintln!(
            "Generated waterways: {} planned rivers, {lakes} lake basins",
            map.islands.iter().map(Island::river_count).sum::<usize>()
        );
        assert!(
            lakes > 0,
            "the river network should contain lake formations"
        );
        for index in 0..(super::super::WORLD_CHUNKS_PER_AXIS as usize).pow(2) {
            world.generate_water_flow_chunk(WorldGenerationProgress::chunk_position(index));
        }
        assert!(
            world.river_flow.len() > 1_000,
            "rivers must seed their downstream directions"
        );
        let mut moving_corners = 0;
        for &tile in world.river_flow.keys() {
            let flow = world
                .get_water_flow(tile)
                .expect("river tiles need a 2x2 flow matrix");
            for velocity in flow.into_iter().flatten() {
                // Projecting a head-on bank collision can stop a corner.
                assert!(velocity.is_finite());
                moving_corners += usize::from(velocity.length_squared() > 0.0);
            }
        }
        assert!(
            moving_corners > 0,
            "river currents must retain motion between banks"
        );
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
                        assert_eq!(chunk.biome[y][x], BiomeType::River);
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
    fn carved_river_flow_turns_with_the_generated_path() {
        let mut world = PhysicalWorld::default();
        for y in -1..=0 {
            for x in -1..=0 {
                world.insert_chunk(
                    IVec2::new(x, y),
                    Chunk {
                        elevation: [[10; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    },
                );
            }
        }
        let path: Vec<_> = (-6..=1)
            .map(|x| IVec2::new(x, -2))
            .chain((-1..=6).map(|y| IVec2::new(1, y)))
            .collect();
        carve_river_channel(&mut world, &path, 3);
        for y in -1..=0 {
            for x in -1..=0 {
                world.generate_water_flow_chunk(IVec2::new(x, y));
            }
        }
        for (tile, direction) in [(IVec2::new(-3, -2), Vec2::X), (IVec2::new(1, 3), Vec2::Y)] {
            for velocity in world.get_water_flow(tile).unwrap().into_iter().flatten() {
                assert!(
                    velocity.dot(direction) > 0.9,
                    "river at {tile:?} flows {velocity:?}"
                );
            }
        }
        let turn = world.water_flow_corner(IVec2::new(1, -1));
        assert!(
            turn.x > 0.0 && turn.y > 0.0,
            "the bend must interpolate both directions"
        );
    }

    #[test]
    fn unmerged_rivers_keep_their_width_from_source_to_outlet() {
        for direction in [IVec2::X, IVec2::Y] {
            for width in [RIVER_SOURCE_WIDTH, 2, 3, 8] {
                let mut world = flat_river_world();
                let path: Vec<_> = (-32..=32).map(|step| direction * step).collect();
                carve_river_channel(&mut world, &path, width);
                let bank = if direction == IVec2::X {
                    IVec2::Y
                } else {
                    IVec2::X
                };

                for &position in &path {
                    let actual_width = (-width..=width)
                        .filter(|&offset| {
                            world.get_tile(position + bank * offset) == Some(TileType::Water)
                        })
                        .count();
                    assert_eq!(
                        actual_width, width as usize,
                        "at {position}, direction {direction}"
                    );
                    assert_eq!(world.river_channels[&position].width, width);
                }
            }
        }
    }
}
