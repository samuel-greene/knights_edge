use bevy::prelude::*;

pub mod shadow;
pub mod fade_effect;
pub mod animations;

use crate::graphics::shadow::spawn_sprites_on_shadows;
use crate::graphics::fade_effect::fade_sprites_near_player_system;

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (
            spawn_sprites_on_shadows,
            fade_sprites_near_player_system
        ));
    }
}