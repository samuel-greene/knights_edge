use crate::graphics::sway::GrassSwayMaterial;
use crate::world_generation::*;
use crate::world_rendering::systems::*;
use crate::world_rendering::*;
use bevy::prelude::*;
use bevy_ecs_tilemap::prelude::*;

const fn sheet(col: u32, row: u32) -> u32 {
    col + (3 - row) * 4
}

const DUAL_GRID_LOOKUP: [u32; 16] = [
    sheet(0, 0), // 0b0000  none
    sheet(0, 3), // 0b0001  BL only
    sheet(1, 0), // 0b0010  BR only
    sheet(3, 3), // 0b0011  BL+BR
    sheet(3, 0), // 0b0100  TL only
    sheet(3, 1), // 0b0101  BL+TL
    sheet(0, 2), // 0b0110  BR+TL diagonal
    sheet(2, 3), // 0b0111  BL+BR+TL
    sheet(0, 1), // 0b1000  TR only
    sheet(2, 0), // 0b1001  BL+TR diagonal
    sheet(1, 3), // 0b1010  BR+TR
    sheet(1, 2), // 0b1011  BL+BR+TR
    sheet(1, 1), // 0b1100  TL+TR
    sheet(3, 2), // 0b1101  BL+TL+TR
    sheet(2, 1), // 0b1110  BR+TL+TR
    sheet(2, 2), // 0b1111  all
];

/// The fully filled stone tile is used for the permanent floor, without masks.
pub(super) const FULL_TILE_TEXTURE: u32 = DUAL_GRID_LOOKUP[15];

pub fn update_dual_grid_tiles(
    physical_world: Res<PhysicalWorld>,
    render_world: Res<RenderWorld>,
    mut dirty_tiles: ResMut<DirtyTiles>,
    storage_query: Query<&TileStorage>,
    mut texture_query: Query<(&mut TileTextureIndex, &mut TileVisible)>,
) {
    dirty_tiles.0.retain(|&pos| {
        let chunk_pos = pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));

        // 1. Is the chunk mapped yet? If not, keep dirty and wait for next frame.
        let Some(render_data) = render_world.chunks.get(&chunk_pos) else {
            return true; // <--- Return TRUE to keep it dirty
        };

        let layer_configs = [
            (render_data.grass_map, TileType::Grass),
            (render_data.lush_grass_map, TileType::LushGrass),
            (render_data.tundra_grass_map, TileType::TundraGrass),
            (render_data.dry_grass_map, TileType::DryGrass),
            (render_data.water_map, TileType::Water),
            (render_data.sand_map, TileType::Sand),
            (render_data.dirt_map, TileType::Dirt),
            (render_data.stone_map, TileType::Stone),
            (render_data.snow_map, TileType::Snow),
        ];

        // 2. Are all the TileStorage components physically in the ECS yet?
        // (Commands take a frame to flush, so we must wait if they aren't)
        for (layer_entity, _) in layer_configs.iter() {
            if storage_query.get(*layer_entity).is_err() {
                return true; // <--- Return TRUE to keep it dirty
            }
        }

        // 3. We have everything we need, it is now safe to process the tiles!
        for (layer_entity, layer_type) in layer_configs {
            let storage = storage_query.get(layer_entity).unwrap(); // Safe due to check above

            let local_pos = TilePos::new(
                pos.x.rem_euclid(CHUNK_SIZE as i32) as u32,
                pos.y.rem_euclid(CHUNK_SIZE as i32) as u32,
            );

            let mask = [
                (pos, 0b0001),
                (pos + IVec2::new(1, 0), 0b0010),
                (pos + IVec2::new(0, 1), 0b0100),
                (pos + IVec2::new(1, 1), 0b1000),
            ]
            .iter()
            .fold(0u32, |acc, (c_pos, bit)| {
                if physical_world.get_tile(*c_pos) == Some(layer_type) {
                    acc | bit
                } else {
                    acc
                }
            });

            if let Some(tile_entity) = storage.get(&local_pos) {
                if let Ok((mut tex, mut visible)) = texture_query.get_mut(tile_entity) {
                    tex.0 = DUAL_GRID_LOOKUP[mask as usize];
                    // Empty layers need no geometry or transparent fragment work.
                    visible.0 = mask != 0;
                }
            }
        }

        // 4. Successfully updated textures, now we can remove it from dirty tiles
        false
    });
}

pub fn dirty_tile_message_monitor(
    mut messages: MessageReader<DirtyTileUpdate>,
    mut dirty_tiles: ResMut<DirtyTiles>,
) {
    for message in messages.read() {
        let tile_pos = message.0;
        // 4. Mark the 4 affected dual-grid tiles as dirty
        // A single physical tile affects itself and the 3 tiles to its bottom-left
        dirty_tiles.0.insert(tile_pos); // Top-Right corner of the visual tile
        dirty_tiles.0.insert(tile_pos + IVec2::new(-1, 0)); // Bottom-Right corner
        dirty_tiles.0.insert(tile_pos + IVec2::new(0, -1)); // Top-Left corner
        dirty_tiles.0.insert(tile_pos + IVec2::new(-1, -1)); // Bottom-Left corner
    }
}

pub fn dirty_foliage_update(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut messages_in: MessageReader<DirtyFoliageUpdate>,
    mut render_world: ResMut<RenderWorld>,
    physical_world: Res<PhysicalWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sway_materials: ResMut<Assets<GrassSwayMaterial>>,
    mut foliage_cache: ResMut<FoliageAssets>, // <--- NEW: Inject the cache
) {
    for message in messages_in.read() {
        let global_tile_pos = message.0;

        // Calculate which chunk this tile belongs to
        let chunk_pos = global_tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));

        let mut chunk = render_world.chunks.get_mut(&chunk_pos);
        // first delete old entity from renderchunk
        if chunk.is_none() {
            warn!(
                "Found a DirtyFoliageUpdate({:?}) sent to an unrendered chunk: {:?}",
                global_tile_pos, chunk_pos
            );
            continue;
        }

        let local_pos = IVec2::new(
            global_tile_pos.x.rem_euclid(CHUNK_SIZE as i32),
            global_tile_pos.y.rem_euclid(CHUNK_SIZE as i32),
        );

        let chunk_ref = chunk.as_mut().unwrap();
        let old_foliage_entity = chunk_ref.foliage.remove(&local_pos);
        if let Some(entity) = old_foliage_entity {
            commands.entity(entity).despawn();
        }

        // then spawn new one and insert to the renderchunk hashmap
        let foliage_type_opt = physical_world.get_foliage(global_tile_pos);
        if foliage_type_opt.is_none() {
            warn!("Updating a foliage entity but there should be no foliage in that position.");
            continue;
        }

        let foliage_type = foliage_type_opt.unwrap();

        // Pass meshes, sway_materials, and the cache to spawn_foliage
        let new_foliage = spawn_foliage(
            &mut commands,
            &asset_server,
            &mut meshes,
            &mut sway_materials,
            &mut foliage_cache, // <--- NEW: Pass it down
            global_tile_pos,
            foliage_type,
        );

        chunk_ref.foliage.insert(local_pos, new_foliage);
    }
}
