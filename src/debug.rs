use bevy::{dev_tools::fps_overlay::*, prelude::*};

use crate::{world_control::TILE_SIZE, world_generation::CHUNK_SIZE};

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins(
                FpsOverlayPlugin {
                    config: FpsOverlayConfig {
                        text_config: TextFont {
                            // Here we define size of our overlay
                            font_size: FontSize::Px(42.0),
                            // If we want, we can use a custom font
                            font: default(),
                            // We could also disable font smoothing,
                            font_smoothing: FontSmoothing::AntiAliased,
                            ..default()
                        },
                        // We can also change color of the overlay
                        text_color: Color::srgb(0.0, 1.0, 0.0),
                        // We can also set the refresh interval for the FPS counter
                        refresh_interval: core::time::Duration::from_millis(300),
                        enabled: true,
                        frame_time_graph_config: FrameTimeGraphConfig {
                            enabled: true,
                            // The minimum acceptable fps
                            min_fps: 60.0,
                            // The target fps
                            target_fps: 120.0,
                        },
                    },
                }
            )
            .insert_resource(DisplayMode::Debug)
            .add_systems(Update, (
                debug_camera_view,
                debug_generated_chunks,
                switch_display_modes,
            )
        );
    }
}

#[derive(Resource)]
enum DisplayMode {
    Normal,
    Debug,
    Developer
}

fn switch_display_modes(
    mut display_mode: ResMut<DisplayMode>,
    mut fps_overlay: ResMut<FpsOverlayConfig>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
) {
    if keyboard_input.just_pressed(KeyCode::F1) {
        *display_mode = DisplayMode::Normal;
        fps_overlay.enabled = false;
    } else if keyboard_input.just_pressed(KeyCode::F2) {
        *display_mode = DisplayMode::Debug;
        fps_overlay.enabled = true;
    } else if keyboard_input.just_pressed(KeyCode::F3) {
        *display_mode = DisplayMode::Developer;
        fps_overlay.enabled = true;
    }
}

fn debug_camera_view(
    mut gizmos: Gizmos,
    display_mode: Res<DisplayMode>,
    players: Query<&mut Transform, With<crate::player::player_camera::PlayerCamera>>
) {
    if matches!(*display_mode, DisplayMode::Normal) {
        return;
    }
    for player_transform in players {
        gizmos.rect_2d(Isometry2d::from_translation(player_transform.translation.xy()), Vec2::new(28. * TILE_SIZE, 15.5 * TILE_SIZE), Color::srgb(0.0, 1.0, 0.0))
    }
}

pub fn debug_generated_chunks(
    mut gizmos: Gizmos,
    world: Res<crate::world_generation::PhysicalWorld>
) {
    for chunk in world.iter_chunks() {
        gizmos.rect_2d(
            Isometry2d::from_translation(Vec2::new(
                chunk.0.x as f32 * CHUNK_SIZE as f32 * TILE_SIZE + CHUNK_SIZE as f32 * TILE_SIZE / 2. + 0.5 * TILE_SIZE, 
                chunk.0.y as f32 * CHUNK_SIZE as f32 * TILE_SIZE + CHUNK_SIZE as f32 * TILE_SIZE / 2. + 0.5 * TILE_SIZE)),
            Vec2::new(CHUNK_SIZE as f32 * TILE_SIZE, CHUNK_SIZE as f32 * TILE_SIZE),
            Color::srgb(0.0, 1.0, 0.0)
        )
    }
}