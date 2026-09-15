use crate::{
    noise::{white_noise_2d, WorldNoiseFunctions},
    player::Player,
    tile_entities::TorchBundle,
    world_generation::{
        BiomeType, Chunk, FoliageType, GeneratedChunkEntities, PhysicalWorld, TileType, CHUNK_SIZE,
        CHUNK_SIZE_USIZE,
    },
    world_rendering::TILE_SIZE,
};
use bevy::prelude::*;

const GENERATION_RADIUS: i32 = 4;
const RETENTION_RADIUS: i32 = 5;
const MAX_CHUNKS_GENERATED_PER_FRAME: usize = 5;

const SEA_LEVEL: f32 = 45.;
const BACK_SHORE: f32 = 50.;

// Non system helper function
fn generate_chunk(
    commands: &mut Commands,
    asset_server: &AssetServer,
    chunk_coord: IVec2,
    world_data: &mut PhysicalWorld,
    generated_entities: &mut GeneratedChunkEntities,
    noise_functions: &WorldNoiseFunctions,
) {
    let height_data = noise_functions.gen_chunk_height(chunk_coord);
    let river_data = noise_functions.gen_chunk_rivers(chunk_coord);
    let temp_data = noise_functions.gen_chunk_temperature(chunk_coord); // <-- NEW
    let moist_data = noise_functions.gen_chunk_moisture(chunk_coord); // <-- NEW
    let dirt_patch_data = noise_functions.gen_chunk_dirt_patches(chunk_coord);

    // (You can still keep dirt_patch_data if you want it as a micro-feature)

    let mut tile_data = [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
    let mut foliage_data = [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
    let mut biome_data = [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];

    for x in 0..CHUNK_SIZE_USIZE {
        for y in 0..CHUNK_SIZE_USIZE {
            let world_position = IVec2::new(
                chunk_coord.x * CHUNK_SIZE as i32 + x as i32,
                chunk_coord.y * CHUNK_SIZE as i32 + y as i32,
            );

            let height_value = height_data[y][x];
            let river_value = river_data[y][x];
            let temp_value = temp_data[y][x];
            let moist_value = moist_data[y][x];
            let dirt_patch_value = dirt_patch_data[y][x];
            let foliage_noise = white_noise_2d(world_position.x, world_position.y);

            // 1. Determine the Biome
            let biome = determine_biome(height_value, temp_value, moist_value);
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
                    if foliage_noise > 0.95 {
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
                    if foliage_noise > 0.95 {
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
                    } else if foliage_noise > 0.79 {
                        let torch = commands
                            .spawn(TorchBundle::new(world_position, false, asset_server))
                            .id();
                        generated_entities
                            .entities
                            .entry(chunk_coord)
                            .or_default()
                            .push(torch);
                    }
                }
                BiomeType::Snow => {
                    tile_data[y][x] = TileType::Snow; // Replace with a Snow tile type later
                    if foliage_noise > 0.98 {
                        foliage_data[y][x] = Some(FoliageType::SpruceTree);
                    }
                    if foliage_noise > 0.96 {
                        foliage_data[y][x] = Some(FoliageType::Stone);
                    } else if foliage_noise > 0.93 {
                        foliage_data[y][x] = Some(FoliageType::DeadGrass);
                    }
                }
            }

            // 3. Post-Processing Overlays (Rivers cut through biomes)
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

                // --- MICRO-FEATURE: Rivers ---
                if river_value > 0.78 && river_value < 0.84 {
                    tile_data[y][x] = TileType::Dirt;
                    foliage_data[y][x] = None;
                } else if river_value > 0.84 {
                    tile_data[y][x] = TileType::Water;
                    foliage_data[y][x] = None;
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

fn determine_biome(elevation: f32, temperature: f32, moisture: f32) -> BiomeType {
    // 1. Water overrides temperature/moisture
    if elevation <= SEA_LEVEL {
        return BiomeType::Ocean;
    }
    if elevation < BACK_SHORE {
        return BiomeType::Beach;
    }

    // 2. Land biomes determined by Whittaker mapping
    if temperature > 0.6 {
        if moisture < 0.4 {
            BiomeType::ScorchedDesert
        } else {
            BiomeType::Forest // Or Jungle
        }
    } else if temperature < 0.4 {
        BiomeType::Snow
    } else {
        if moisture > 0.55 {
            BiomeType::Forest
        } else {
            BiomeType::Plains
        }
    }
}

fn world_pos_to_chunk_coord(world_pos: Vec2) -> IVec2 {
    let chunk_width = CHUNK_SIZE as f32 * TILE_SIZE;
    (world_pos / chunk_width).floor().as_ivec2()
}

pub fn generate_chunks_around_player(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut world_data: ResMut<PhysicalWorld>,
    mut generated_entities: ResMut<GeneratedChunkEntities>,
    noise_functions: Res<WorldNoiseFunctions>,

    player_query: Query<&GlobalTransform, With<Player>>,
) {
    let Ok(transform) = player_query.single() else {
        return;
    };
    let player_chunk_coord = world_pos_to_chunk_coord(transform.translation().xy());

    let mut candidates = (-GENERATION_RADIUS..=GENERATION_RADIUS)
        .flat_map(|y| (-GENERATION_RADIUS..=GENERATION_RADIUS).map(move |x| IVec2::new(x, y)))
        .collect::<Vec<_>>();
    candidates.sort_by_key(|offset| (offset.length_squared(), offset.y, offset.x));

    let mut generated_chunks = 0;
    for offset in candidates {
        let chunk_coord = player_chunk_coord + offset;
        if world_data.chunk_exists(chunk_coord) {
            continue;
        }

        generate_chunk(
            &mut commands,
            &asset_server,
            chunk_coord,
            &mut world_data,
            &mut generated_entities,
            &noise_functions,
        );

        generated_chunks += 1;
        if generated_chunks == MAX_CHUNKS_GENERATED_PER_FRAME {
            break;
        }
    }
}

pub fn cleanup_distant_physical_chunks(
    mut commands: Commands,
    mut world_data: ResMut<PhysicalWorld>,
    mut generated_entities: ResMut<GeneratedChunkEntities>,
    player_query: Query<&GlobalTransform, With<Player>>,
) {
    let Ok(transform) = player_query.single() else {
        return;
    };
    let player_chunk = world_pos_to_chunk_coord(transform.translation().xy());

    let chunks_to_remove = world_data
        .iter_chunks()
        .keys()
        .copied()
        .filter(|chunk_pos| {
            let distance = (*chunk_pos - player_chunk).abs();
            distance.x > RETENTION_RADIUS || distance.y > RETENTION_RADIUS
        })
        .collect::<Vec<_>>();

    for chunk_pos in chunks_to_remove {
        world_data.remove_chunk(chunk_pos);
        if let Some(entities) = generated_entities.entities.remove(&chunk_pos) {
            for entity in entities {
                commands.entity(entity).despawn();
            }
        }
    }
}
