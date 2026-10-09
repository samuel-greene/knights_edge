use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;

pub mod shadow;
pub mod fade_effect;
pub mod animations;
pub mod weather;
pub mod particles;
pub mod sway;
pub mod minimap;

use crate::graphics::shadow::spawn_sprites_on_shadows;
use crate::graphics::fade_effect::fade_sprites_near_player_system;
use crate::graphics::sway::GrassSwayMaterial;
use crate::graphics::weather::{RainMaterial, WeatherState, follow_player, setup_weather, update_weather_state, update_weather_time};
use crate::graphics::particles::{ParticleEmission, animate_weather_particles, emit_ambient_particles, emit_rain_splashes};

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app
        .insert_resource(WeatherState::Raining)
        .init_resource::<ParticleEmission>()
        .add_plugins(Material2dPlugin::<RainMaterial>::default())
        .add_plugins(Material2dPlugin::<GrassSwayMaterial>::default())
        .add_systems(Startup, (
            setup_weather,
        ))
        .add_systems(Update, (
            spawn_sprites_on_shadows,
            fade_sprites_near_player_system,
            update_weather_time,
            follow_player,
            update_weather_state,
            emit_ambient_particles,
            emit_rain_splashes,
            animate_weather_particles
        ));
    }
}
