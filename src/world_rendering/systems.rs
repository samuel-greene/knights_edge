use bevy::{asset::RenderAssetUsages, mesh::Indices, prelude::*};
use bevy_ecs_tilemap::prelude::*;
use bevy_light_2d::prelude::*;
use std::collections::HashMap;
use crate::{assets::load_random_from_asset_dir, graphics::{fade_effect::FadeNearPlayer, shadow::Shadow, sway::GrassSwayMaterial}, player::player_camera::PlayerCamera, world_control::world_to_chunk, world_generation::*};
use super::*;

const RENDER_CHUNK_SIZE: u32 = CHUNK_SIZE * 2;

// --- NEW CACHING RESOURCE ---
// Caches our dynamically generated meshes and materials so we don't 
// crash the GPU by making thousands of copies per chunk.
#[derive(Resource, Default)]
pub struct FoliageAssets {
    // We use a tuple of (width, height) as the key for meshes to keep it simple and safe
    pub meshes: HashMap<(u32, u32), Handle<Mesh>>,
    // We use the file path as the key for the materials
    pub materials: HashMap<String, Handle<GrassSwayMaterial>>,
}

pub fn render_chunk_requests(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut chunk_messages: MessageReader<RenderChunkRequest>,
    mut render_world: ResMut<RenderWorld>,
    physical_world: Res<PhysicalWorld>,
    materials: Res<GlobalMaterials>,
    mut dirty_tiles: ResMut<DirtyTiles>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sway_materials: ResMut<Assets<GrassSwayMaterial>>,
    // --- NEW ---
    mut foliage_cache: ResMut<FoliageAssets>,
) {
    for request in chunk_messages.read() {
        let chunk_pos = request.0;
        if render_world.is_rendered(chunk_pos) {
            warn!("Chunk is already rendered: {:?}", chunk_pos);
            continue;
        }

        // Spawn layer entities
        let grass_map = commands.spawn_empty().id();
        let lush_grass_map = commands.spawn_empty().id();
        let water_map = commands.spawn_empty().id();
        let sand_map =  commands.spawn_empty().id();
        let dirt_map =  commands.spawn_empty().id();
        let stone_map =  commands.spawn_empty().id();
        let snow_map = commands.spawn_empty().id();

        let mut foliage_entities: HashMap<IVec2, Entity> = HashMap::new();

        let mut grass_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut lush_grass_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut water_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut sand_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut dirt_storage =  TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut stone_storage =  TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut snow_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));

        let global_origin = chunk_pos * CHUNK_SIZE as i32;

        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                let global_tile_pos = global_origin + ivec2(x as i32, y as i32);
                let chunk_tile_pos = TilePos::new(x as u32, y as u32);

                spawn_tile_entity(&mut commands, chunk_tile_pos, grass_map, &mut grass_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, lush_grass_map, &mut lush_grass_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, water_map, &mut water_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, sand_map,  &mut sand_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, dirt_map,  &mut dirt_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, stone_map,  &mut stone_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, snow_map, &mut snow_storage);

                dirty_tiles.0.insert(global_tile_pos);

                let foliage_option = physical_world.get_foliage(global_tile_pos);
                if let Some(foliage_type) = foliage_option {
                    foliage_entities.insert(
                        IVec2::new(x as i32, y as i32),
                        spawn_foliage(
                            &mut commands, 
                            &asset_server, 
                            &mut meshes,
                            &mut sway_materials,
                            &mut foliage_cache, // Pass the cache in
                            global_tile_pos, 
                            foliage_type
                        )
                    );
                }
            }
        }

         // add right column of left chunk and top row of bottom chunk to dirty_tiles
        for i in 0 .. CHUNK_SIZE {
            dirty_tiles.0.insert(global_origin + IVec2::new(i as i32, -1));
        }
        for i in 0 .. CHUNK_SIZE {
            dirty_tiles.0.insert(global_origin + IVec2::new(-1, i as i32));
        }
        dirty_tiles.0.insert(global_origin + IVec2::new(-1,-1));

        render_world.chunks.insert(chunk_pos, RenderChunk::new(
            grass_map,
            lush_grass_map,
            water_map,
            sand_map,
            dirt_map,
            stone_map,
            snow_map,
            foliage_entities
        ));

        let layers = vec![
            (snow_map, snow_storage,   Some(materials.snow.clone()),  "tilesets/snow_tile_set.png".to_string(),  -94),
            (lush_grass_map, lush_grass_storage, Some(materials.lush_grass.clone()), "tilesets/lush_grass_tile_set.png".to_string(), -95),
            (grass_map, grass_storage, Some(materials.grass.clone()), "tilesets/grass_tile_set.png".to_string(), -96),
            (water_map, water_storage, Some(materials.water.clone()), "tilesets/water_tile_set_masked.png".to_string(), -97),
            (sand_map,  sand_storage,  None,                          "tilesets/sand_tile_set.png".to_string(),  -98),
            (dirt_map,  dirt_storage,  Some(materials.dirt.clone()),  "tilesets/dirt_tile_set.png".to_string(),  -99),
            (stone_map, stone_storage, None,                          "tilesets/stone_tile_set.png".to_string(), -100),
        ];
        
        spawn_tile_maps(&mut commands, &asset_server, global_origin, layers);
    }
}

fn spawn_tile_entity(
    commands: &mut Commands,
    tile_pos: TilePos,
    tile_map_id: Entity,
    tile_storage: &mut TileStorage,
) -> Entity{
    let tile_entity = commands.spawn(TileBundle {
        position: tile_pos,
        tilemap_id: TilemapId(tile_map_id),
        ..Default::default()
    }).id();
    
    commands.entity(tile_map_id).add_child(tile_entity);
    tile_storage.set(&tile_pos, tile_entity);
    tile_entity
}

fn spawn_tile_maps(
    commands: &mut Commands,
    asset_server: &AssetServer,
    chunk_origin: IVec2,
    layers: Vec<(Entity, TileStorage, Option<MaterialTilemapHandle<impl MaterialTilemap + std::default::Default>>, String, i32)>,
) {
    let render_settings = TilemapRenderSettings {
        render_chunk_size: UVec2::splat(RENDER_CHUNK_SIZE),
        ..Default::default()
    };

    let world_offset = Vec2::new(
        chunk_origin.x as f32 * TILE_SIZE + 1.0 * TILE_SIZE,
        chunk_origin.y as f32 * TILE_SIZE + 1.0 * TILE_SIZE,
    );

    for (entity, storage, material, texture_path, z) in layers {
        let texture = TilemapTexture::Single(asset_server.load(texture_path));
        let transform = Transform::from_xyz(world_offset.x, world_offset.y, z as f32);
        let tile_size = TilemapTileSize::new(TILE_SIZE, TILE_SIZE);
        let grid_size = TilemapGridSize::new(TILE_SIZE, TILE_SIZE);
        let size = TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE);

        if material.is_some() { // Grass
            commands.entity(entity).insert(MaterialTilemapBundle {
                grid_size, size, storage, texture, tile_size, transform, render_settings,
                material: material.unwrap(),
                ..Default::default()
            });
        } else { // Water
            commands.entity(entity).insert(TilemapBundle {
                grid_size, size, storage, texture, tile_size, transform, render_settings,
                ..Default::default()
            });
        }
    }
}

pub fn cleanup_distant_chunks(
    mut commands: Commands,
    mut render_world: ResMut<RenderWorld>,
    player_query: Query<&Transform, With<PlayerCamera>>, 
) {
    let Ok(player_transform) = player_query.single() else { return };
    let player_chunk = world_to_chunk(player_transform.translation.truncate());
    
    let render_distance = 3; // Adjust based on screen size

    render_world.chunks.retain(|&pos, entities| {
        let dist = (pos - player_chunk).abs();
        if dist.x > render_distance || dist.y > render_distance {
            entities.despawn_all(&mut commands);
            false 
        } else {
            true
        }
    });
}

pub fn render_nearby_chunks(
    player_query: Query<&Transform, With<PlayerCamera>>,
    render_world: Res<RenderWorld>,
    physical_world: Res<PhysicalWorld>,
    mut chunk_requests: MessageWriter<RenderChunkRequest>,
) {
    let Ok(player_transform) = player_query.single() else { return };
    
    let player_chunk = world_to_chunk(player_transform.translation.truncate());
    
    for x in -3..3 {
        for y in -3..2 {
            let chunk_pos = player_chunk + IVec2::new(x, y);
            
            if !render_world.is_rendered(chunk_pos) && physical_world.chunk_exists(chunk_pos) {
                chunk_requests.write(RenderChunkRequest(chunk_pos));
            }
        }
    }
}

pub fn shader_startup(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut materials: ResMut<Assets<BasicTileMapOverlayMaterial>>,
) {
    let grass_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/grass_overlay.png"),
    }));
    let lush_grass_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/lush_grass_overlay.png"),
    }));
    let water_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/water_overlay.png"),
    }));
    let dirt_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/dirt_overlay.png"),
    }));
    let snow_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/snow_overlay.png"),
    }));

    commands.insert_resource(GlobalMaterials {
        grass: grass_handle,
        lush_grass: lush_grass_handle,
        water: water_handle,
        dirt: dirt_handle,
        snow: snow_handle
    });
}

pub fn spawn_foliage(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    sway_materials: &mut ResMut<Assets<GrassSwayMaterial>>,
    foliage_cache: &mut ResMut<FoliageAssets>, // <--- NEW
    global_tile_pos: IVec2,
    foliage_type: FoliageType,
) -> Entity {
    let true_position = global_tile_pos.as_vec2() * TILE_SIZE;

    let mut foliage_entity = commands.spawn((
        YSort,
        Transform::from_xyz(true_position.x + (0.5 * TILE_SIZE), true_position.y, 0.),
        foliage_type
    ));
    
    // Extracted configuration logic
    let path: String;
    let size: Vec2;
    let mut sway_speed: f32;
    let sway_intensity: f32;
    let mut fades_near_player = false;
    let casts_light_shadow = matches!(
        foliage_type,
        FoliageType::OakTree
            | FoliageType::BirchTree
            | FoliageType::SpruceTree
            | FoliageType::SmallCactus
            | FoliageType::Stone
    );

    match foliage_type {
        FoliageType::Dandelion => {
            path = load_random_from_asset_dir("dandelion", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0); 
            sway_speed = 3.0;             
            sway_intensity = 0.1;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));   
        }
        FoliageType::TallGrass => {
            path = load_random_from_asset_dir("tall_grass", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 32.0); 
            sway_speed = 3.0;             
            sway_intensity = 0.1;         
        }
        FoliageType::OakTree => {
            path = load_random_from_asset_dir("oak_tree", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(48.0, 80.0); 
            sway_speed = 1.0;             
            sway_intensity = 0.02;        
            fades_near_player = true;
            foliage_entity.insert((
                Shadow(Vec2::new(1.,8.)),
                FadeNearPlayer::bottom_center(size),
            ));
        }
        FoliageType::PinkFlower => {
            path = load_random_from_asset_dir("pink_flower", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0);
            sway_speed = 2.5;
            sway_intensity = 0.08;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::BirchTree => {
            path = load_random_from_asset_dir("birch_tree", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(48.0, 80.0); 
            sway_speed = 1.0;             
            sway_intensity = 0.02;        
            fades_near_player = true;
            foliage_entity.insert((
                Shadow(Vec2::new(1.,8.)),
                FadeNearPlayer::bottom_center(size),
            ));
        }
        FoliageType::SpruceTree => {
            path = load_random_from_asset_dir("spruce_tree", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(48.0, 80.0); 
            sway_speed = 1.0;             
            sway_intensity = 0.02;        
            fades_near_player = true;
            foliage_entity.insert((
                Shadow(Vec2::new(1.,8.)),
                FadeNearPlayer::bottom_center(size),
            ));
        }
        FoliageType::DeadGrass => {
            path = load_random_from_asset_dir("dead_grass", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0); 
            sway_speed = 6.5;
            sway_intensity = 0.01;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::SmallCactus => {
            path = load_random_from_asset_dir("small_cactus", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0); 
            sway_speed = 1.2;
            sway_intensity = 0.05;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::Stone => {
            path = load_random_from_asset_dir("stone", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0); 
            sway_speed = 1.2;
            sway_intensity = 0.05;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::SmallFlowers => {
            path = load_random_from_asset_dir("small_flowers", "png").unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0); 
            sway_speed = 0.2;
            sway_intensity = 0.09;
        }
    };

    // Keep motion stable across runs while making neighboring foliage feel independent.
    // Trees use unique fadeable materials, so this gives each one a separate tempo and phase.
    let sway_seed = foliage_sway_seed(global_tile_pos);
    sway_speed *= 0.82 + sway_seed * 0.36;
    let sway_phase = sway_seed * std::f32::consts::TAU;

    // 1. Get or Create the Mesh based on its pixel dimensions
    let size_key = (size.x as u32, size.y as u32);
    let mesh_handle = foliage_cache.meshes.entry(size_key).or_insert_with(|| {
        meshes.add(create_bottom_aligned_quad(size))
    }).clone();

    // 2. Get or Create the Material based on the texture path
    let material_handle = if fades_near_player {
        // Alpha is per material, so fadeable foliage needs its own material instead
        // of sharing the cached one with every instance of the same texture.
        sway_materials.add(GrassSwayMaterial {
            params: Vec4::new(sway_speed, sway_intensity, sway_phase, 1.0),
            texture: asset_server.load(&path),
        })
    } else {
        foliage_cache.materials.entry(path.clone()).or_insert_with(|| {
            let texture = asset_server.load(&path);
            sway_materials.add(GrassSwayMaterial {
                params: Vec4::new(sway_speed, sway_intensity, sway_phase, 1.0),
                texture,
            })
        }).clone()
    };

    // 3. Attach handles to the entity
    foliage_entity.insert((
        Mesh2d(mesh_handle),
        MeshMaterial2d(material_handle),
    ));

    let foliage_entity_id = foliage_entity.id();
    drop(foliage_entity);

    // if casts_light_shadow {
    //     let half_size = match foliage_type {
    //         FoliageType::OakTree | FoliageType::BirchTree | FoliageType::SpruceTree => {
    //             Vec2::new(6.0, 8.0)
    //         }
    //         _ => Vec2::new(6.0, 6.0),
    //     };

    //     commands.entity(foliage_entity_id).with_children(|parent| {
    //         parent.spawn((
    //             LightOccluder2d {
    //                 shape: LightOccluder2dShape::Rectangle { half_size },
    //             },
    //             Transform::from_xyz(0.0, 8.0, 0.0),
    //         ));
    //     });
    // }

    foliage_entity_id
}

/// A cheap, deterministic 0..1 seed for per-tile visual variation.
fn foliage_sway_seed(tile_pos: IVec2) -> f32 {
    let mut hash = (tile_pos.x as u32).wrapping_mul(0x9E37_79B9)
        ^ (tile_pos.y as u32).wrapping_mul(0x85EB_CA6B);
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x7FEB_352D);
    hash = (hash ^ (hash >> 15)).wrapping_mul(0x846C_A68B);
    ((hash ^ (hash >> 16)) as f32) / (u32::MAX as f32)
}

// 2. System to update the Z position based on Y position.
// A tiny X contribution gives same-row sprites a stable depth ordering. Without it,
// two trees beside one another are coplanar and their swaying pixels can z-fight.
const Y_SORT_X_TIE_BREAKER: f32 = 0.005;
pub fn y_sort_system(mut query: Query<&mut Transform, With<YSort>>) {
    for mut transform in query.iter_mut() {
        transform.translation.z = -(transform.translation.y
            + transform.translation.x * Y_SORT_X_TIE_BREAKER)
            / 100.0;
    }
}

fn create_bottom_aligned_quad(size: Vec2) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    let hw = size.x / 2.0;
    let h = size.y;
    
    // Bottom edge is at Y=0, Top edge is at Y=h
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-hw, 0.0, 0.0],
            [hw, 0.0, 0.0],
            [hw, h, 0.0],
            [-hw, h, 0.0],
        ],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![
            [0.0, 1.0], // bottom-left
            [1.0, 1.0], // bottom-right
            [1.0, 0.0], // top-right
            [0.0, 0.0], // top-left
        ],
    );
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    mesh
}
