use bevy::{asset::RenderAssetUsages, mesh::Indices, prelude::*};
use bevy_ecs_tilemap::prelude::*;
use crate::{assets::load_random_from_asset_dir, graphics::{fade_effect::FadeNearPlayer, shadow::Shadow, sway::GrassSwayMaterial}, world_generation::*};
use super::*;

const RENDER_CHUNK_SIZE: u32 = CHUNK_SIZE * 2;

pub fn render_chunk_requests(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut chunk_messages: MessageReader<RenderChunkRequest>,
    mut render_world: ResMut<RenderWorld>,
    physical_world: Res<PhysicalWorld>,
    materials: Res<GlobalMaterials>,
    mut dirty_tiles: ResMut<DirtyTiles>,
    // --- NEW ---
    mut meshes: ResMut<Assets<Mesh>>,
    mut sway_materials: ResMut<Assets<GrassSwayMaterial>>,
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
            (snow_map, snow_storage,   Some(materials.snow.clone()),  "tilesets/snow_tile_set.png".to_string(),  -994),
            (lush_grass_map, lush_grass_storage, Some(materials.lush_grass.clone()), "tilesets/lush_grass_tile_set.png".to_string(), -995),
            (grass_map, grass_storage, Some(materials.grass.clone()), "tilesets/grass_tile_set.png".to_string(), -996),
            (water_map, water_storage, Some(materials.water.clone()), "tilesets/water_tile_set_masked.png".to_string(), -997),
            (sand_map,  sand_storage,  None,                          "tilesets/sand_tile_set.png".to_string(),  -998),
            (dirt_map,  dirt_storage,  Some(materials.dirt.clone()),  "tilesets/dirt_tile_set.png".to_string(),  -999),
            (stone_map, stone_storage, None,                          "tilesets/stone_tile_set.png".to_string(), -1000),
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
    player_query: Query<&Transform, With<Camera>>, 
) {
    let Ok(player_transform) = player_query.single() else { return };
    let player_pos = player_transform.translation.truncate();
    let player_chunk = (player_pos / (CHUNK_SIZE as f32 * TILE_SIZE)).as_ivec2();
    
    let render_distance = 3; // Adjust based on screen size

    render_world.chunks.retain(|&pos, entities| {
        let dist = (pos - player_chunk).abs();
        if dist.x > render_distance || dist.y > render_distance {
            // Recursive despawn handles the tilemap and all its child tiles
            entities.despawn_all(&mut commands);
            false 
        } else {
            true
        }
    });
}

pub fn render_nearby_chunks(
    player_query: Query<&Transform, With<Camera>>,
    render_world: Res<RenderWorld>,
    physical_world: Res<PhysicalWorld>,
    mut chunk_requests: MessageWriter<RenderChunkRequest>,
) {
    let Ok(player_transform) = player_query.single() else { return };
    
    // 1. Determine the player's current chunk
    let player_pos = player_transform.translation.truncate();
    let chunk_unit = CHUNK_SIZE as f32 * TILE_SIZE;
    let player_chunk = (player_pos / chunk_unit).as_ivec2();
    
    // 2. Define the radius (in chunks) to render around the player
    // A value of 2 renders a 5x5 chunk area (the center + 2 in every direction)
    // let render_distance = 2;

    for x in -3..3 {
        for y in -3..2 {
            let chunk_pos = player_chunk + IVec2::new(x, y);
            
            // 3. Only request a render if it's not already in the RenderWorld
            if !render_world.is_rendered(chunk_pos) && physical_world.chunk_exists(chunk_pos) {
                // warn!("attempting render {:?}...", chunk_pos);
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

// pub fn spawn_foliage(
//     commands: &mut Commands,
//     asset_server: &AssetServer,
//     global_tile_pos: IVec2,
//     foliage_type: FoliageType,
// ) -> Entity {
//     let true_position = global_tile_pos.as_vec2() * TILE_SIZE;

//     let mut foliage_entity = commands.spawn((
//         Anchor::BOTTOM_CENTER,
//         YSort,
//         Transform::from_xyz(true_position.x + (0.5 * TILE_SIZE), true_position.y, 0.),
//         // bottom center of image is drawn at bottom center of tile
//         foliage_type
//     ));
//     let asset;

//     match foliage_type {
//         FoliageType::BirchTree => {
//             if let Some(path) = load_random_from_asset_dir("birch_tree", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 Shadow(Vec2::new(1.,8.)),
//                 FadeNearPlayer,
//             ))
//         }
//         FoliageType::SpruceTree => {
//             if let Some(path) = load_random_from_asset_dir("spruce_tree", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 Shadow(Vec2::new(1.,8.)),
//                 FadeNearPlayer
//             ))
//         }
//         FoliageType::OakTree => {
//             if let Some(path) = load_random_from_asset_dir("oak_tree", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 Shadow(Vec2::new(1.,8.)),
//                 FadeNearPlayer
//             ))
//         }
//         FoliageType::PinkFlower => {
//             if let Some(path) = load_random_from_asset_dir("pink_flower", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 Shadow(Vec2::new(0.,7.))
//             ))
//         }
//         FoliageType::TallGrass => {
//             if let Some(path) = load_random_from_asset_dir("tall_grass", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 // Shadow(Vec2::new(1.,8.))
//             ))
//         }
//         FoliageType::DeadGrass => {
//             if let Some(path) = load_random_from_asset_dir("dead_grass", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 // Shadow(Vec2::new(0.,10.))
//             ))
//         }
//         FoliageType::SmallCactus => {
//             if let Some(path) = load_random_from_asset_dir("small_cactus", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 Shadow(Vec2::new(0.,7.))
//             ))
//         }
//         FoliageType::SmallFlowers => {
//             if let Some(path) = load_random_from_asset_dir("small_flowers", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 // Shadow(Vec2::new(0.,6.))
//             ))
//         }
//         FoliageType::Stone => {
//             if let Some(path) = load_random_from_asset_dir("stone", "png") {
//                 asset = asset_server.load(path);
//             } else {
//                 asset = asset_server.load("unknown_asset.png");
//             }
//             foliage_entity.insert((
//                 Sprite {
//                     image: asset,
//                     ..default()
//                 },
//                 Shadow(Vec2::new(0.,6.))
//             ))
//         }
//     };

//     foliage_entity.id()
// }

pub fn spawn_foliage(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut ResMut<Assets<Mesh>>,
    sway_materials: &mut ResMut<Assets<GrassSwayMaterial>>,
    global_tile_pos: IVec2,
    foliage_type: FoliageType,
) -> Entity {
    let true_position = global_tile_pos.as_vec2() * TILE_SIZE;

    // Remove Anchor::BOTTOM_CENTER, our custom mesh handles that now.
    let mut foliage_entity = commands.spawn((
        YSort,
        Transform::from_xyz(true_position.x + (0.5 * TILE_SIZE), true_position.y, 0.),
        foliage_type
    ));
    
    let asset;
    
    // Define fallback sizes and sway params based on the foliage type
    let size: Vec2;
    let sway_speed: f32;
    let sway_intensity: f32;

    match foliage_type {
        FoliageType::TallGrass => {
            asset = asset_server.load(load_random_from_asset_dir("tall_grass", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(16.0, 32.0); // Replace with your actual pixel dimensions
            sway_speed = 3.0;             // Fast swaying
            sway_intensity = 0.1;         // Large bend
        }
        FoliageType::OakTree => {
            asset = asset_server.load(load_random_from_asset_dir("oak_tree", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(48.0, 80.0); // Replace with your actual pixel dimensions
            sway_speed = 1.0;             // Slow swaying
            sway_intensity = 0.02;        // Minimal bend (stiff trunk)
            foliage_entity.insert((Shadow(Vec2::new(1.,8.)), FadeNearPlayer));
        }
        FoliageType::PinkFlower => {
            asset = asset_server.load(load_random_from_asset_dir("pink_flower", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(16.0, 16.0);
            sway_speed = 2.5;
            sway_intensity = 0.08;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::BirchTree => {
            asset = asset_server.load(load_random_from_asset_dir("birch_tree", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(48.0, 80.0); // Replace with your actual pixel dimensions
            sway_speed = 1.0;             // Slow swaying
            sway_intensity = 0.02;        // Minimal bend (stiff trunk)
            foliage_entity.insert((Shadow(Vec2::new(1.,8.)), FadeNearPlayer));
        }
        FoliageType::SpruceTree => {
            asset = asset_server.load(load_random_from_asset_dir("spruce_tree", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(48.0, 80.0); // Replace with your actual pixel dimensions
            sway_speed = 1.0;             // Slow swaying
            sway_intensity = 0.02;        // Minimal bend (stiff trunk)
            foliage_entity.insert((Shadow(Vec2::new(1.,8.)), FadeNearPlayer));
        }
        FoliageType::DeadGrass => {
            asset = asset_server.load(load_random_from_asset_dir("dead_grass", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(16.0, 16.0); // Replace with your actual pixel dimensions
            sway_speed = 6.5;
            sway_intensity = 0.01;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::SmallCactus => {
            asset = asset_server.load(load_random_from_asset_dir("small_cactus", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(16.0, 16.0); // Replace with your actual pixel dimensions
            sway_speed = 1.2;
            sway_intensity = 0.05;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::Stone => {
            asset = asset_server.load(load_random_from_asset_dir("stone", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(16.0, 16.0); // Replace with your actual pixel dimensions
            sway_speed = 1.2;
            sway_intensity = 0.05;
            foliage_entity.insert(Shadow(Vec2::new(0.,7.)));
        }
        FoliageType::SmallFlowers => {
            asset = asset_server.load(load_random_from_asset_dir("small_flowers", "png").unwrap_or_else(|| "unknown_asset.png".into()));
            size = Vec2::new(16.0, 16.0); // Replace with your actual pixel dimensions
            sway_speed = 0.2;
            sway_intensity = 0.09;
            // foliage_entity.insert();
        }
        // _ => {
        //     asset = asset_server.load("unknown_asset.png");
        //     size = Vec2::new(16.0, 16.0);
        //     sway_speed = 0.0; // No sway for rocks, etc.
        //     sway_intensity = 0.0;
        // }
    };

    // Insert the Shader Material and Mesh
    foliage_entity.insert((
        Mesh2d(meshes.add(create_bottom_aligned_quad(size))),
        MeshMaterial2d(sway_materials.add(GrassSwayMaterial {
            params: Vec4::new(sway_speed, sway_intensity, 0.0, 0.0),
            texture: asset,
        })),
    ));

    foliage_entity.id()
}


// 2. System to update the Z position based on Y position
pub fn y_sort_system(mut query: Query<&mut Transform, With<YSort>>) {
    for mut transform in query.iter_mut() {
        // Divide Y by a large number (e.g., 100.0 or 1000.0) so your Z values
        // stay within a valid 2D rendering range (typically -1000.0 to 1000.0).
        // A negative sign ensures higher Y values (bottom of screen) get smaller
        // Z indices so they are rendered on top.
        transform.translation.z = -transform.translation.y / 100.0;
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