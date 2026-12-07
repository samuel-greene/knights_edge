use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;

pub mod shadow;
pub mod fade_effect;
pub mod animations;
pub mod weather;
pub mod particles;
pub mod particle_effects;
pub mod sway;
pub mod minimap;
pub mod reflection;
pub mod tree_shake;

use crate::graphics::shadow::spawn_sprites_on_shadows;
use crate::graphics::fade_effect::fade_sprites_near_player_system;
use crate::graphics::sway::GrassSwayMaterial;
use crate::graphics::weather::{RainMaterial, WeatherState, follow_player, setup_weather, update_weather_state, update_weather_time};
use crate::graphics::particles::{ParticleEmission, animate_weather_particles, emit_ambient_particles, emit_rain_splashes};
use crate::graphics::reflection::WaterReflectionMaterial;

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "graphics/water_reflection.wgsl");
        app
        .add_plugins(particle_effects::ParticleEffectsPlugin)
        .insert_resource(WeatherState::Clear)
        .init_resource::<ParticleEmission>()
        .add_plugins(Material2dPlugin::<RainMaterial>::default())
        .add_plugins(Material2dPlugin::<GrassSwayMaterial>::default())
        .add_plugins(Material2dPlugin::<WaterReflectionMaterial>::default())
        .add_systems(Startup, (
            setup_weather,
        ))
        .add_systems(Update, (
            spawn_sprites_on_shadows,
            fade_sprites_near_player_system,
            update_weather_time,
            follow_player,
            update_weather_state,
            emit_ambient_particles.after(crate::daycycle::update_day_cycle),
            emit_rain_splashes,
            animate_weather_particles,
        ))
        .add_systems(Update, (
            tree_shake::shake_trees_on_sword_hit,
            tree_shake::animate_tree_shakes,
        ).chain().after(crate::inventory::handle_item_abilities));
    }
}
