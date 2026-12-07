use crate::graphics::sway::GrassSwayMaterial;
use crate::daycycle::DayCycle;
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
pub(super) const EMPTY_TILE_TEXTURE: u32 = DUAL_GRID_LOOKUP[0];

pub(super) const DUAL_GRID_OFFSETS: [IVec2; 4] = [IVec2::ZERO, IVec2::X, IVec2::Y, IVec2::ONE];

pub(super) fn dual_grid_index(samples: [Option<TileType>; 4], layer: TileType) -> u32 {
    let mask = samples.into_iter().enumerate().fold(0, |mask, (index, tile)| {
        mask | (usize::from(tile == Some(layer)) << index)
    });
    DUAL_GRID_LOOKUP[mask]
}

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

        let corners = DUAL_GRID_OFFSETS.map(|offset| pos + offset);
        let painted_water = corners
            .iter()
            .any(|&corner| physical_world.has_painted_water(corner));
        if painted_water && render_data.painted_water_map.is_none() {
            return true;
        }
        let ground = corners.map(|corner| physical_world.get_ground_tile(corner));
        let water = corners.map(|corner| physical_world.get_tile(corner));
        let layers = [
            (render_data.grass_map, TileType::Grass),
            (render_data.lush_grass_map, TileType::LushGrass),
            (render_data.tundra_grass_map, TileType::TundraGrass),
            (render_data.dry_grass_map, TileType::DryGrass),
            (render_data.water_map, TileType::Water),
            (render_data.sand_map, TileType::Sand),
            (render_data.dirt_map, TileType::Dirt),
            (render_data.stone_map, TileType::Stone),
            (render_data.snow_map, TileType::Snow),
        ]
        .into_iter()
        .chain(
            render_data
                .painted_water_map
                .map(|map| (map, TileType::Water)),
        );

        // 2. Are all the TileStorage components physically in the ECS yet?
        // (Commands take a frame to flush, so we must wait if they aren't)
        for (layer_entity, _) in layers.clone() {
            if storage_query.get(layer_entity).is_err() {
                return true; // <--- Return TRUE to keep it dirty
            }
        }

        // 3. We have everything we need, it is now safe to process the tiles!
        for (layer_entity, layer_type) in layers {
            let storage = storage_query.get(layer_entity).unwrap(); // Safe due to check above

            let local_pos = TilePos::new(
                pos.x.rem_euclid(CHUNK_SIZE as i32) as u32,
                pos.y.rem_euclid(CHUNK_SIZE as i32) as u32,
            );

            let samples = if layer_type == TileType::Water {
                // Route the whole dual-grid tile to one depth, so a water edge
                // shared by painted and natural tiles never blends twice.
                if (layer_entity == render_data.water_map) == painted_water {
                    [None; 4]
                } else {
                    water
                }
            } else {
                ground
            };
            let index = dual_grid_index(samples, layer_type);

            if let Some(tile_entity) = storage.get(&local_pos) {
                if let Ok((mut tex, mut visible)) = texture_query.get_mut(tile_entity) {
                    tex.0 = index;
                    // Empty layers need no geometry or transparent fragment work.
                    visible.0 = index != EMPTY_TILE_TEXTURE;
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
    clock: Res<DayCycle>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut sway_materials: ResMut<Assets<GrassSwayMaterial>>,
    mut foliage_cache: ResMut<FoliageAssets>,
) {
    for message in messages_in.read() {
        let global_tile_pos = message.0;

        let chunk_size = IVec2::splat(CHUNK_SIZE as i32);
        let chunk_pos = global_tile_pos.div_euclid(chunk_size);
        let Some(chunk) = render_world.chunks.get_mut(&chunk_pos) else {
            continue;
        };

        let local_pos = global_tile_pos.rem_euclid(chunk_size);
        if let Some(entity) = chunk.foliage.remove(&local_pos) {
            commands.entity(entity).despawn();
        }

        if let Some(prop) = spawn_tile_prop(
            &mut commands,
            &asset_server,
            &mut meshes,
            &mut sway_materials,
            &mut foliage_cache,
            &physical_world,
            global_tile_pos,
            clock.day,
        ) {
            chunk.foliage.insert(local_pos, prop);
        }
    }
}
