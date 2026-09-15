use bevy::prelude::*;
use super::world_generation::*;
use super::world_rendering::*;

pub use super::world_generation::TileType;
pub use super::world_rendering::TILE_SIZE;

#[derive(Message)]
pub struct TileChange {
    pos: IVec2,
    kind: TileType
}
impl TileChange {
    pub fn new(pos: IVec2, kind: TileType) -> Self {
        Self {
            pos,
            kind
        }
    }
}
#[derive(Message)]
pub struct FoliageChange {
    pos: IVec2,
    kind: FoliageType
}
impl FoliageChange {
    pub fn new(pos: IVec2, kind: FoliageType) -> Self {
        Self {
            pos,
            kind
        }
    }
}
pub struct WorldControlPlugin;

impl Plugin for WorldControlPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_message::<TileChange>()
            .add_message::<FoliageChange>()
            .add_systems(Update, (
                execute_tile_changes,
                execute_foliage_changes
            ));
    }
}

fn execute_tile_changes(
    mut messages_in: MessageReader<TileChange>,
    mut dirty_message_out: MessageWriter<DirtyTileUpdate>,
    mut physical_world: ResMut<PhysicalWorld>,
) {
    for message in messages_in.read() {
        let tile_pos = message.pos;
        let tile_type = message.kind;

        physical_world.set_tile(tile_pos, tile_type);
        dirty_message_out.write(DirtyTileUpdate(tile_pos));
    }
}

fn execute_foliage_changes(
    mut messages_in: MessageReader<FoliageChange>,
    mut messages_out: MessageWriter<DirtyFoliageUpdate>,
    mut physical_world: ResMut<PhysicalWorld>,
) {
    for message in messages_in.read() {
        let tile_pos = message.pos;
        let foliage_type = message.kind;

        physical_world.set_foliage(tile_pos, foliage_type);
        messages_out.write(DirtyFoliageUpdate(tile_pos));
    }
}

// Helpers
pub fn world_to_tile(pos: Vec2) -> Vec2 {
    pos / TILE_SIZE
}

pub fn world_to_int_tile(pos: Vec2) -> IVec2 {
    IVec2::new(
        (pos.x / TILE_SIZE).floor() as i32,
        (pos.y / TILE_SIZE).floor() as i32,
    )
}

/// Converts a world-space position to its owning chunk using floor-based tile math.
/// This remains correct for positions west or south of the origin.
pub fn world_to_chunk(pos: Vec2) -> IVec2 {
    world_to_int_tile(pos).div_euclid(IVec2::splat(CHUNK_SIZE as i32))
}

pub fn tile_to_world(tile: IVec2) -> Vec2 {
    // Multiplies by 16 and adds 8.0 to target the exact center of the pixel-art tile
    Vec2::new(
        tile.x as f32 * TILE_SIZE + (TILE_SIZE / 2.0),
        tile.y as f32 * TILE_SIZE + (TILE_SIZE / 2.0),
    )
}
