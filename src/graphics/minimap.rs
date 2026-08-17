use bevy::prelude::*;

use crate::{player::Player, world_control::world_to_int_tile, world_generation::PhysicalWorld};

#[derive(Component)]
struct MiniMap;

fn update_minimap(
    minimap: Single<&mut MiniMap>,
    player: Single<&Transform, With<Player>>,
    world: Res<PhysicalWorld>,
) {
    // world.get_tile(tile_pos)
    for x in -8 .. 8 {
        for y in -8 .. 8 {
            let world_tile = world_to_int_tile(player.translation.xy());
            
        }
    }
}