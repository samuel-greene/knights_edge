use bevy::{
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d},
};

use crate::player::Player;

#[derive(Component)]
pub struct RainScreen;

#[derive(Resource, PartialEq)]
pub enum WeatherState {
    Clear,
    Raining,
}
impl WeatherState {
    fn is_clear(&self) -> bool {
        if *self == WeatherState::Clear {
            true
        } else {
            false
        }
    }
}

const RAIN_SHADER_PATH: &str = "shaders/rain_overlay.wgsl";

pub fn setup_weather(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RainMaterial>>,
    // asset_server: Res<AssetServer>,
) {
    commands.spawn((
        RainScreen,
        Mesh2d(meshes.add(Rectangle::default())),
        MeshMaterial2d(materials.add(RainMaterial {
            resolution: Vec2::new(30. * 16., 20. * 16.), // Matches Transform scale
            time: 0.0,
        })),
        Transform::default().with_scale(Vec3::new(32. * 16., 20. * 16., 128.)),
    ));
}

pub fn update_weather_state(
    state: Res<WeatherState>,
    rain_screen: Single<&mut Visibility, With<RainScreen>>,
) {
    if state.is_clear() {
        *(rain_screen.into_inner()) = Visibility::Hidden;
    } else {
        *(rain_screen.into_inner()) = Visibility::Visible;
    }
}

pub fn update_weather_time(time: Res<Time>, mut materials: ResMut<Assets<RainMaterial>>) {
    // Iterate through all loaded WeatherMaterials and update their time
    for (_, material) in materials.iter_mut() {
        material.time = time.elapsed_secs();
    }
}

pub fn follow_player(
    player_transform: Single<&Transform, With<Player>>,
    mut weather_screen: Single<&mut Transform, (With<RainScreen>, Without<Player>)>,
) {
    weather_screen.translation = weather_screen
        .translation
        .with_xy(player_transform.translation.xy());
    weather_screen.translation.z = player_transform.translation.z + 100.;
}

// This is the struct that will be passed to your shader
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct RainMaterial {
    #[uniform(0)]
    pub resolution: Vec2,
    #[uniform(0)]
    pub time: f32, // Stored in the same uniform buffer binding
}

/// The Material2d trait is very configurable, but comes with sensible defaults for all methods.
/// You only need to implement functions for features that need non-default behavior. See the Material2d api docs for details!
impl Material2d for RainMaterial {
    fn fragment_shader() -> ShaderRef {
        RAIN_SHADER_PATH.into()
    }

    // This overrides the default Opaque mode and enables transparency
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
