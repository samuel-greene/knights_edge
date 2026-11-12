use bevy::{asset::RenderAssetUsages, mesh::Indices, prelude::*};
use bevy_ecs_tilemap::prelude::*;
// use bevy_light_2d::prelude::*;
use super::*;
use crate::{
    assets::load_random_from_asset_dir,
    graphics::{fade_effect::FadeNearPlayer, shadow::Shadow, sway::GrassSwayMaterial},
    player::player_camera::PlayerCamera,
    world_control::world_to_chunk,
    world_generation::*,
};
use std::collections::HashMap;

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
    tile_rendering_mode: Res<TileRenderingMode>,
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

        // A fully opaque floor fills transparent corners of every dual-grid layer.
        let stone_floor_map = commands.spawn_empty().id();

        // Spawn layer entities
        let grass_map = commands.spawn_empty().id();
        let lush_grass_map = commands.spawn_empty().id();
        let tundra_grass_map = commands.spawn_empty().id();
        let dry_grass_map = commands.spawn_empty().id();
        let water_map = commands.spawn_empty().id();
        let sand_map = commands.spawn_empty().id();
        let dirt_map = commands.spawn_empty().id();
        let stone_map = commands.spawn_empty().id();
        let snow_map = commands.spawn_empty().id();

        let mut foliage_entities: HashMap<IVec2, Entity> = HashMap::new();

        let mut stone_floor_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut grass_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut lush_grass_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut tundra_grass_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut dry_grass_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut water_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut sand_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut dirt_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut stone_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));
        let mut snow_storage = TileStorage::empty(TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE));

        let global_origin = chunk_pos * CHUNK_SIZE as i32;

        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                let global_tile_pos = global_origin + ivec2(x as i32, y as i32);
                let chunk_tile_pos = TilePos::new(x as u32, y as u32);

                let floor = spawn_tile_entity(
                    &mut commands,
                    chunk_tile_pos,
                    stone_floor_map,
                    &mut stone_floor_storage,
                );
                commands.entity(floor).insert((
                    TileTextureIndex(super::tile_selection::FULL_TILE_TEXTURE),
                    TileVisible(true),
                ));
                spawn_tile_entity(&mut commands, chunk_tile_pos, grass_map, &mut grass_storage);
                spawn_tile_entity(
                    &mut commands,
                    chunk_tile_pos,
                    lush_grass_map,
                    &mut lush_grass_storage,
                );
                spawn_tile_entity(
                    &mut commands,
                    chunk_tile_pos,
                    tundra_grass_map,
                    &mut tundra_grass_storage,
                );
                spawn_tile_entity(
                    &mut commands,
                    chunk_tile_pos,
                    dry_grass_map,
                    &mut dry_grass_storage,
                );
                spawn_tile_entity(&mut commands, chunk_tile_pos, water_map, &mut water_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, sand_map, &mut sand_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, dirt_map, &mut dirt_storage);
                spawn_tile_entity(&mut commands, chunk_tile_pos, stone_map, &mut stone_storage);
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
                            foliage_type,
                        ),
                    );
                }
            }
        }

        // add right column of left chunk and top row of bottom chunk to dirty_tiles
        for i in 0..CHUNK_SIZE {
            dirty_tiles
                .0
                .insert(global_origin + IVec2::new(i as i32, -1));
        }
        for i in 0..CHUNK_SIZE {
            dirty_tiles
                .0
                .insert(global_origin + IVec2::new(-1, i as i32));
        }
        dirty_tiles.0.insert(global_origin + IVec2::new(-1, -1));

        render_world.chunks.insert(
            chunk_pos,
            RenderChunk::new(
                stone_floor_map,
                grass_map,
                lush_grass_map,
                tundra_grass_map,
                dry_grass_map,
                water_map,
                sand_map,
                dirt_map,
                stone_map,
                snow_map,
                foliage_entities,
            ),
        );

        let layers = vec![
            (
                snow_map,
                snow_storage,
                Some(materials.snow.clone()),
                "tilesets/snow_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 9,
            ),
            (
                lush_grass_map,
                lush_grass_storage,
                Some(materials.lush_grass.clone()),
                "tilesets/lush_grass_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 8,
            ),
            (
                grass_map,
                grass_storage,
                Some(materials.grass.clone()),
                "tilesets/grass_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 5,
            ),
            (
                tundra_grass_map,
                tundra_grass_storage,
                Some(materials.tundra_grass.clone()),
                "tilesets/grass_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 6,
            ),
            (
                dry_grass_map,
                dry_grass_storage,
                Some(materials.dry_grass.clone()),
                "tilesets/grass_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 7,
            ),
            (
                water_map,
                water_storage,
                Some(materials.water.clone()),
                "tilesets/water_tile_set_masked.png".to_string(),
                TERRAIN_FLOOR_Z + 1,
            ),
            (
                sand_map,
                sand_storage,
                None,
                "tilesets/sand_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 3,
            ),
            (
                dirt_map,
                dirt_storage,
                Some(materials.dirt.clone()),
                "tilesets/dirt_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 2,
            ),
            (
                stone_map,
                stone_storage,
                None,
                "tilesets/stone_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z + 4,
            ),
            (
                stone_floor_map,
                stone_floor_storage,
                None,
                "tilesets/stone_tile_set.png".to_string(),
                TERRAIN_FLOOR_Z,
            ),
        ];

        spawn_tile_maps(
            &mut commands,
            &asset_server,
            global_origin,
            layers,
            *tile_rendering_mode,
        );
    }
}

fn spawn_tile_entity(
    commands: &mut Commands,
    tile_pos: TilePos,
    tile_map_id: Entity,
    tile_storage: &mut TileStorage,
) -> Entity {
    let tile_entity = commands
        .spawn(TileBundle {
            position: tile_pos,
            tilemap_id: TilemapId(tile_map_id),
            visible: TileVisible(false),
            ..Default::default()
        })
        .id();

    commands.entity(tile_map_id).add_child(tile_entity);
    tile_storage.set(&tile_pos, tile_entity);
    tile_entity
}

fn spawn_tile_maps(
    commands: &mut Commands,
    asset_server: &AssetServer,
    chunk_origin: IVec2,
    layers: Vec<(
        Entity,
        TileStorage,
        Option<MaterialTilemapHandle<impl MaterialTilemap + std::default::Default>>,
        String,
        i32,
    )>,
    tile_rendering_mode: TileRenderingMode,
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
        let transform = terrain_tilemap_transform(world_offset, z as f32, tile_rendering_mode);
        let tile_size = TilemapTileSize::new(TILE_SIZE, TILE_SIZE);
        let grid_size = TilemapGridSize::new(TILE_SIZE, TILE_SIZE);
        let size = TilemapSize::new(CHUNK_SIZE, CHUNK_SIZE);

        if material.is_some() {
            // Grass
            commands.entity(entity).insert(MaterialTilemapBundle {
                grid_size,
                size,
                storage,
                texture,
                tile_size,
                transform,
                render_settings,
                material: material.unwrap(),
                ..Default::default()
            });
        } else {
            // Water
            commands.entity(entity).insert(TilemapBundle {
                grid_size,
                size,
                storage,
                texture,
                tile_size,
                transform,
                render_settings,
                ..Default::default()
            });
        }

        commands
            .entity(entity)
            .insert(TerrainTilemapOrigin(world_offset));
    }
}

/// The unprojected map origin lets us safely switch render modes without trying
/// to reconstruct it from an already-scaled transform.
#[derive(Component)]
pub(crate) struct TerrainTilemapOrigin(Vec2);

fn terrain_tilemap_transform(origin: Vec2, z: f32, mode: TileRenderingMode) -> Transform {
    let vertical_scale = mode.vertical_scale();
    Transform::from_xyz(origin.x, origin.y * vertical_scale, z).with_scale(Vec3::new(
        1.0,
        vertical_scale,
        1.0,
    ))
}

/// F4 toggles a terrain-only perspective projection. Both the map transform and
/// its chunk origin are scaled so adjacent chunks remain seamless.
pub fn toggle_tile_rendering_mode(
    mut tile_rendering_mode: ResMut<TileRenderingMode>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut tilemaps: Query<(&TerrainTilemapOrigin, &mut Transform)>,
) {
    if !keyboard_input.just_pressed(KeyCode::F4) {
        return;
    }

    *tile_rendering_mode = tile_rendering_mode.toggled();
    for (origin, mut transform) in &mut tilemaps {
        let z = transform.translation.z;
        *transform = terrain_tilemap_transform(origin.0, z, *tile_rendering_mode);
    }
}

pub fn cleanup_distant_chunks(
    mut commands: Commands,
    mut render_world: ResMut<RenderWorld>,
    player_query: Query<&Transform, With<PlayerCamera>>,
) {
    let Ok(player_transform) = player_query.single() else {
        return;
    };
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
    let Ok(player_transform) = player_query.single() else {
        return;
    };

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
        ..default()
    }));
    let lush_grass_handle =
        MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
            scale: 0.006944444, // scale (1/144)
            mask_overlay: asset_server.load("tilesets/lush_grass_overlay.png"),
            ..default()
        }));
    // These materials reuse the grass atlas/overlay and preserve its pixel shading.
    let tundra_grass_handle =
        MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
            scale: 0.006944444,
            mask_overlay: asset_server.load("tilesets/grass_overlay.png"),
            grass_recolor: Vec4::new(0.135, 0.32, 0.27, 1.0),
            ..default()
        }));
    let dry_grass_handle =
        MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
            scale: 0.006944444,
            mask_overlay: asset_server.load("tilesets/grass_overlay.png"),
            grass_recolor: Vec4::new(0.40, 0.25, 0.105, 1.0),
            ..default()
        }));
    let water_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/water_overlay.png"),
        water: WaterSurfaceSettings {
            enabled: 1,
            seed: rand::random::<f32>() * 4096.0,
            ..default()
        },
        ..default()
    }));
    let dirt_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/dirt_overlay.png"),
        ..default()
    }));
    let snow_handle = MaterialTilemapHandle::from(materials.add(BasicTileMapOverlayMaterial {
        scale: 0.006944444, // scale (1/144)
        mask_overlay: asset_server.load("tilesets/snow_overlay.png"),
        ..default()
    }));

    commands.insert_resource(GlobalMaterials {
        grass: grass_handle,
        lush_grass: lush_grass_handle,
        tundra_grass: tundra_grass_handle,
        dry_grass: dry_grass_handle,
        water: water_handle,
        dirt: dirt_handle,
        snow: snow_handle,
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
    let position_offset = foliage_position_offset(global_tile_pos);

    let mut foliage_entity = commands.spawn((
        YSort,
        YSortOffset(FOLIAGE_Y_SORT_OFFSET),
        // Keep the artwork anchored to the tile; YSortOffset controls its depth pivot.
        Transform::from_xyz(
            true_position.x + (0.5 * TILE_SIZE) + position_offset.x,
            true_position.y + position_offset.y,
            0.,
        ),
        foliage_type,
    ));

    // Extracted configuration logic
    let path: String;
    let size: Vec2;
    let mut sway_speed: f32;
    let sway_intensity: f32;
    let mut fades_near_player = false;

    match foliage_type {
        FoliageType::Dandelion => {
            path = load_random_from_asset_dir("dandelion", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0);
            sway_speed = 3.0;
            sway_intensity = 0.1;
            foliage_entity.insert(Shadow(Vec2::new(0., 7.)));
        }
        FoliageType::TallGrass => {
            path = load_random_from_asset_dir("tall_grass", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 32.0);
            sway_speed = 3.0;
            sway_intensity = 0.1;
            foliage_entity.insert(YSortOffset(2.0));
        }
        FoliageType::DenseGrass => {
            path = load_random_from_asset_dir("dense_grass", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(18.0, 32.0);
            sway_speed = 2.2;
            sway_intensity = 0.08;
            foliage_entity.insert((Shadow(Vec2::new(0., 5.)), YSortOffset(1.0)));
        }
        FoliageType::OakTree => {
            path = load_random_from_asset_dir("oak_tree", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(48.0, 80.0);
            sway_speed = 1.0;
            sway_intensity = 0.02;
            fades_near_player = true;
            foliage_entity.insert((
                Shadow(Vec2::new(1., 8.)),
                YSortOffset(2.5),
                FadeNearPlayer::bottom_center(size),
            ));
        }
        FoliageType::PinkFlower => {
            path = load_random_from_asset_dir("pink_flower", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0);
            sway_speed = 2.5;
            sway_intensity = 0.08;
            foliage_entity.insert((Shadow(Vec2::new(0., 7.)), YSortOffset(2.0)));
        }
        FoliageType::BirchTree => {
            path = load_random_from_asset_dir("birch_tree", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(48.0, 80.0);
            sway_speed = 1.0;
            sway_intensity = 0.02;
            fades_near_player = true;
            foliage_entity.insert((
                Shadow(Vec2::new(1., 8.)),
                YSortOffset(2.5),
                FadeNearPlayer::bottom_center(size),
            ));
        }
        FoliageType::SpruceTree => {
            path = load_random_from_asset_dir("spruce_tree", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(48.0, 80.0);
            sway_speed = 1.0;
            sway_intensity = 0.02;
            fades_near_player = true;
            foliage_entity.insert((
                Shadow(Vec2::new(1., 8.)),
                YSortOffset(2.5),
                FadeNearPlayer::bottom_center(size),
            ));
        }
        FoliageType::DeadGrass => {
            path = load_random_from_asset_dir("dead_grass", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0);
            sway_speed = 6.5;
            sway_intensity = 0.01;
            foliage_entity.insert((Shadow(Vec2::new(0., 10.)), YSortOffset(16.0)));
        }
        FoliageType::SmallCactus => {
            path = load_random_from_asset_dir("small_cactus", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0);
            sway_speed = 1.2;
            sway_intensity = 0.05;
            foliage_entity.insert(Shadow(Vec2::new(0., 7.)));
        }
        FoliageType::Stone => {
            path = load_random_from_asset_dir("stone", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0);
            sway_speed = 1.2;
            sway_intensity = 0.05;
            foliage_entity.insert(Shadow(Vec2::new(0., 7.)));
        }
        FoliageType::SmallFlowers => {
            path = load_random_from_asset_dir("small_flowers", "png")
                .unwrap_or_else(|| "unknown_asset.png".into());
            size = Vec2::new(16.0, 16.0);
            sway_speed = 0.2;
            sway_intensity = 0.09;
            foliage_entity.insert(YSortOffset(16.0));
        }
    };

    // Keep motion stable across runs while making neighboring foliage feel independent.
    // Trees use unique fadeable materials, so this gives each one a separate tempo and phase.
    let sway_seed = foliage_sway_seed(global_tile_pos);
    sway_speed *= 0.82 + sway_seed * 0.36;
    let sway_phase = sway_seed * std::f32::consts::TAU;

    // 1. Get or Create the Mesh based on its pixel dimensions
    let size_key = (size.x as u32, size.y as u32);
    let mesh_handle = foliage_cache
        .meshes
        .entry(size_key)
        .or_insert_with(|| meshes.add(create_bottom_aligned_quad(size)))
        .clone();

    // 2. Get or Create the Material based on the texture path
    let material_handle = if fades_near_player {
        // Alpha is per material, so fadeable foliage needs its own material instead
        // of sharing the cached one with every instance of the same texture.
        sway_materials.add(GrassSwayMaterial {
            params: Vec4::new(sway_speed, sway_intensity, sway_phase, 1.0),
            hit_bend: 0.0,
            texture: asset_server.load(&path),
        })
    } else {
        foliage_cache
            .materials
            .entry(path.clone())
            .or_insert_with(|| {
                let texture = asset_server.load(&path);
                sway_materials.add(GrassSwayMaterial {
                    params: Vec4::new(sway_speed, sway_intensity, sway_phase, 1.0),
                    hit_bend: 0.0,
                    texture,
                })
            })
            .clone()
    };

    // 3. Attach handles to the entity
    foliage_entity.insert((Mesh2d(mesh_handle), MeshMaterial2d(material_handle)));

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

/// A stable, pixel-aligned 1–2px placement variation that avoids a visible grid.
/// It is derived from the tile coordinate so streamed chunks always regenerate the
/// foliage at the same location.
fn foliage_position_offset(tile_pos: IVec2) -> Vec2 {
    let x_seed = foliage_sway_seed(tile_pos + IVec2::new(17, -29));
    let y_seed = foliage_sway_seed(tile_pos + IVec2::new(-41, 13));
    let offset_axis = |seed: f32| match (seed * 4.0) as u8 {
        0 => -2.0,
        1 => -1.0,
        2 => 1.0,
        _ => 2.0,
    };
    Vec2::new(offset_axis(x_seed), offset_axis(y_seed))
}

// 2. System to update the Z position based on Y position.
// A tiny X contribution gives same-row sprites a stable depth ordering. Without it,
// two trees beside one another are coplanar and their swaying pixels can z-fight.
const Y_SORT_X_TIE_BREAKER: f32 = 0.005;
/// Foliage sorts from its upper half, so the player only passes behind it after
/// travelling meaningfully into the tile rather than at its bottom edge.
const FOLIAGE_Y_SORT_OFFSET: f32 = 1.0;

/// Returns the depth used by dynamic and static world sprites alike.
pub fn y_sort_z(position: Vec2) -> f32 {
    -(position.y + position.x * Y_SORT_X_TIE_BREAKER) / 100.0
}

/// The ground-plane anchor shared by sorting and the Z-layer debug markers.
pub fn y_sort_pivot(position: Vec2, offset: f32) -> Vec2 {
    position + Vec2::Y * offset
}

pub fn y_sort_system(mut query: Query<(&mut Transform, Option<&YSortOffset>), With<YSort>>) {
    for (mut transform, sort_offset) in query.iter_mut() {
        let offset = sort_offset.map_or(0.0, |offset| offset.0);
        transform.translation.z = y_sort_z(y_sort_pivot(transform.translation.xy(), offset));
    }
}

fn create_bottom_aligned_quad(size: Vec2) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    let hw = size.x / 2.0;
    let h = size.y;

    // Bottom edge is at Y=0, Top edge is at Y=h
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-hw, 0.0, 0.0], [hw, 0.0, 0.0], [hw, h, 0.0], [-hw, h, 0.0]],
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

#[cfg(test)]
mod terrain_tests {
    use super::*;

    #[test]
    fn debug_pivots_follow_the_same_offsets_as_dynamic_depth_sorting() {
        for offset in [None, Some(6.0), Some(3.0), Some(-2.0)] {
            let mut app = App::new();
            app.add_systems(Update, y_sort_system);
            let entity = app.world_mut().spawn((YSort, Transform::default())).id();
            if let Some(value) = offset { app.world_mut().entity_mut(entity).insert(YSortOffset(value)); }
            for position in [Vec2::new(10.0, 20.0), Vec2::new(-500.0, 1200.0)] {
                app.world_mut().get_mut::<Transform>(entity).unwrap().translation = position.extend(0.0);
                app.update();
                let transform = app.world().get::<Transform>(entity).unwrap();
                let pivot = y_sort_pivot(transform.translation.xy(), offset.unwrap_or(0.0));
                assert_eq!(pivot, Vec2::new(position.x, position.y + offset.unwrap_or(0.0)));
                let expected_z = -(pivot.y + pivot.x * Y_SORT_X_TIE_BREAKER) / 100.0;
                assert!((transform.translation.z - expected_z).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn flowing_water_is_enabled_only_for_water_and_keeps_its_seed() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<BasicTileMapOverlayMaterial>()
            .add_systems(Startup, shader_startup);
        app.update();
        let handles = app.world().resource::<GlobalMaterials>();
        let materials = app
            .world()
            .resource::<Assets<BasicTileMapOverlayMaterial>>();
        for land in [
            &handles.grass,
            &handles.lush_grass,
            &handles.tundra_grass,
            &handles.dry_grass,
            &handles.dirt,
            &handles.snow,
        ] {
            assert_eq!(materials.get(&land.0).unwrap().water.enabled, 0);
        }
        let water = handles.water.0.clone();
        let settings = &materials.get(&water).unwrap().water;
        assert_eq!(settings.enabled, 1);
        let seed = settings.seed;
        let mut buffer =
            bevy::render::render_resource::encase::UniformBuffer::new(Vec::<u8>::new());
        buffer
            .write(settings)
            .expect("water settings must serialize for the GPU");
        assert_eq!(
            buffer.into_inner().len(),
            64,
            "must match the WGSL uniform layout"
        );
        app.update();
        let materials = app
            .world()
            .resource::<Assets<BasicTileMapOverlayMaterial>>();
        assert_eq!(materials.get(&water).unwrap().water.seed, seed);
    }

    #[test]
    fn biome_grass_materials_reuse_artwork_with_distinct_palettes() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<BasicTileMapOverlayMaterial>()
            .add_systems(Startup, shader_startup);
        app.update();
        let handles = app.world().resource::<GlobalMaterials>();
        let materials = app
            .world()
            .resource::<Assets<BasicTileMapOverlayMaterial>>();
        let original = materials.get(&handles.grass.0).unwrap();
        let cold = materials.get(&handles.tundra_grass.0).unwrap();
        let dry = materials.get(&handles.dry_grass.0).unwrap();
        assert_eq!(original.mask_overlay, cold.mask_overlay);
        assert_eq!(original.mask_overlay, dry.mask_overlay);
        assert_eq!(original.grass_recolor.w, 0.0);
        assert_eq!(cold.grass_recolor.w, 1.0);
        assert_eq!(dry.grass_recolor.w, 1.0);
        assert!(
            cold.grass_recolor.y > cold.grass_recolor.z
                && cold.grass_recolor.z > cold.grass_recolor.x
        );
        assert!(
            dry.grass_recolor.x > dry.grass_recolor.y && dry.grass_recolor.y > dry.grass_recolor.z
        );
        assert_eq!(cold.water.enabled, 0);
        assert_eq!(dry.water.enabled, 0);
    }

    #[test]
    fn stone_floor_covers_every_cell_and_layers_survive_tile_edits() {
        let mut physical = PhysicalWorld::default();
        physical.insert_chunk(
            IVec2::ZERO,
            Chunk {
                elevation: [[-1.0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            },
        );
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<GrassSwayMaterial>()
            .insert_resource(physical)
            .init_resource::<GlobalMaterials>()
            .init_resource::<TileRenderingMode>()
            .init_resource::<DirtyTiles>()
            .init_resource::<RenderWorld>()
            .init_resource::<FoliageAssets>()
            .add_message::<RenderChunkRequest>()
            .add_message::<DirtyTileUpdate>()
            .add_systems(
                Update,
                (
                    render_chunk_requests,
                    tile_selection::dirty_tile_message_monitor,
                    tile_selection::update_dual_grid_tiles,
                )
                    .chain(),
            );
        app.world_mut()
            .write_message(RenderChunkRequest(IVec2::ZERO));
        app.update();
        let chunk = &app.world().resource::<RenderWorld>().chunks[&IVec2::ZERO];
        let floor = chunk.stone_floor_map;
        let grass_layers = [
            (chunk.grass_map, TileType::Grass),
            (chunk.tundra_grass_map, TileType::TundraGrass),
            (chunk.dry_grass_map, TileType::DryGrass),
        ];
        let TilemapTexture::Single(floor_texture) =
            app.world().get::<TilemapTexture>(floor).unwrap()
        else {
            panic!("expected a single stone atlas");
        };
        let path = app
            .world()
            .resource::<AssetServer>()
            .get_path(floor_texture.id())
            .unwrap();
        assert!(path.path().ends_with("tilesets/stone_tile_set.png"));
        for (layer, _) in grass_layers {
            let storage = app.world().get::<TileStorage>(layer).unwrap();
            let tile = storage.get(&TilePos::new(0, 0)).unwrap();
            assert!(
                !app.world().get::<TileVisible>(tile).unwrap().0,
                "empty grass layers should not draw"
            );
        }
        let water = chunk.water_map;
        let sand = chunk.sand_map;
        let stone = chunk.stone_map;
        let depth = |entity| app.world().get::<Transform>(entity).unwrap().translation.z;
        assert!(depth(floor) < depth(water));
        assert!(depth(water) < WATER_REFLECTION_Z);
        assert!(WATER_REFLECTION_Z < depth(sand));
        assert!(depth(water) < depth(stone));
        let northern_corner =
            Vec2::splat(crate::world_generation::WORLD_SIZE_TILES as f32 / 2.0 * TILE_SIZE);
        assert!(depth(chunk.snow_map) < y_sort_z(northern_corner));
        for tile in [
            TileType::Stone,
            TileType::Sand,
            TileType::Grass,
            TileType::TundraGrass,
            TileType::DryGrass,
            TileType::Water,
        ] {
            app.world_mut()
                .resource_mut::<PhysicalWorld>()
                .set_tile(IVec2::ZERO, tile);
            app.world_mut().write_message(DirtyTileUpdate(IVec2::ZERO));
            app.update();
            for (layer, kind) in grass_layers {
                let storage = app.world().get::<TileStorage>(layer).unwrap();
                let entity = storage.get(&TilePos::new(0, 0)).unwrap();
                assert_eq!(
                    app.world().get::<TileVisible>(entity).unwrap().0,
                    tile == kind
                );
            }
            let storage = app.world().get::<TileStorage>(floor).unwrap();
            for x in 0..CHUNK_SIZE {
                for y in 0..CHUNK_SIZE {
                    let entity = storage
                        .get(&TilePos::new(x, y))
                        .expect("floor cannot have gaps");
                    assert_eq!(
                        app.world().get::<TileTextureIndex>(entity).unwrap().0,
                        tile_selection::FULL_TILE_TEXTURE
                    );
                    assert!(app.world().get::<TileVisible>(entity).unwrap().0);
                }
            }
        }
        // Despawning a streamed chunk also owns and removes its floor tiles.
        let mut chunk = app
            .world_mut()
            .resource_mut::<RenderWorld>()
            .chunks
            .remove(&IVec2::ZERO)
            .unwrap();
        let floor_tiles: Vec<_> = app.world().get::<Children>(floor).unwrap().iter().collect();
        let mut commands = app.world_mut().commands();
        chunk.despawn_all(&mut commands);
        app.world_mut().flush();
        assert!(app.world().get_entity(floor).is_err());
        assert!(
            floor_tiles
                .into_iter()
                .all(|entity| app.world().get_entity(entity).is_err())
        );
    }
}
