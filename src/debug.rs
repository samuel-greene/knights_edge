use bevy::{
    dev_tools::fps_overlay::*, 
    post_process::effect_stack::Vignette, 
    prelude::*
};

use crate::{
    graphics::animations::FacingDirection, player::player_camera::VIGNETTE_INTENSITY, world_control::{TILE_SIZE, tile_to_world, world_to_int_tile, world_to_tile}, world_generation::{CHUNK_SIZE, PhysicalWorld}
};

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins(FpsOverlayPlugin {
                config: FpsOverlayConfig {
                    text_config: TextFont {
                        font_size: FontSize::Px(42.0),
                        font: default(),
                        font_smoothing: FontSmoothing::AntiAliased,
                        ..default()
                    },
                    text_color: Color::srgb(0.0, 1.0, 0.0),
                    refresh_interval: core::time::Duration::from_millis(300),
                    enabled: true,
                    frame_time_graph_config: FrameTimeGraphConfig {
                        enabled: true,
                        min_fps: 60.0,
                        target_fps: 120.0,
                    },
                },
            })
            .insert_resource(DisplayMode::Normal)
            .add_systems(Startup, debug_init)
            .add_systems(Update, (
                debug_camera_view,
                update_debug_info,
                debug_generated_chunks,
                switch_display_modes,
            ));
    }
}

#[derive(Resource)]
enum DisplayMode {
    Normal,
    Debug,
    Developer
}

#[derive(Component)]
pub struct DebugInfoText;

fn switch_display_modes(
    mut display_mode: ResMut<DisplayMode>,
    mut fps_overlay: ResMut<FpsOverlayConfig>,
    mut vignettes: Query<&mut Vignette>,
    mut debug_text_vis: Single<&mut Visibility, With<DebugInfoText>>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
) {
    // Moved to F4, F5, F6 to stop conflicting with Bevy's default RenderDebug hotkeys
    if keyboard_input.just_pressed(KeyCode::F1) {
        *display_mode = DisplayMode::Normal;
        fps_overlay.enabled = false;
        fps_overlay.frame_time_graph_config.enabled = false;
        vignettes.iter_mut().for_each(|mut v| v.intensity = VIGNETTE_INTENSITY);
        
        **debug_text_vis = Visibility::Hidden; 
        
    } else if keyboard_input.just_pressed(KeyCode::F2) {
        *display_mode = DisplayMode::Debug;
        fps_overlay.enabled = true;
        fps_overlay.frame_time_graph_config.enabled = false;
        vignettes.iter_mut().for_each(|mut v| v.intensity = VIGNETTE_INTENSITY);
        
        **debug_text_vis = Visibility::Inherited;
        
    } else if keyboard_input.just_pressed(KeyCode::F3) {
        *display_mode = DisplayMode::Developer;
        fps_overlay.enabled = true;
        fps_overlay.frame_time_graph_config.enabled = true;
        vignettes.iter_mut().for_each(|mut v| v.intensity = 0.0);
        
        **debug_text_vis = Visibility::Inherited;
    }
}

fn debug_init(mut commands: Commands) {
    commands.spawn((
        Text::new("Debug Menu Not Updating"),
        TextLayout {
            justify: Justify::Left,
            ..default()
        },
        // This pins the UI element to the top right of the screen
        Node {
            position_type: PositionType::Absolute,
            top: px(158.),
            left: px(12.),
            ..default()
        },
        DebugInfoText
    ));
}

fn update_debug_info(
    display_mode: Res<DisplayMode>,
    mut debug_text: Single<&mut Text, With<DebugInfoText>>,
    world: Res<PhysicalWorld>,
    players: Query<(&Transform, &FacingDirection), With<crate::player::Player>>
) {
    if matches!(*display_mode, DisplayMode::Normal) {
        return;
    }
    
    // Using get_single prevents rapid overwriting if multiple cameras exist, 
    // and safely does nothing if the player hasn't spawned yet.
    if let Ok((transform, facing)) = players.single() {
        let bevy_pos = transform.translation;
        let exact_world_pos = world_to_tile(bevy_pos.xy());
        let tile_pos = world_to_int_tile(bevy_pos.xy());
        
        // Replaced {:?} with {:.2} for floating points to prevent jittering text
        debug_text.0 = format!(
            "Tile Position: X: {:.2}, Y: {:.2}\n\
            Bevy Position: X: {:.2}, Y: {:.2}, Z: {:.2}\n\
            Biome: {:?}\n\
            Facing: {:?}\n\
            Elevation: {:?}\n\
            Foliage: {:?}\n\
            ",
            exact_world_pos.x, exact_world_pos.y,
            bevy_pos.x, bevy_pos.y, bevy_pos.z,
            world.get_biome(tile_pos),
            facing,
            world.get_elevation(tile_pos),
            world.get_foliage(tile_pos)
        );
    }
}

fn debug_camera_view(
    mut gizmos: Gizmos,
    display_mode: Res<DisplayMode>,
    players: Query<&Transform, With<crate::player::player_camera::PlayerCamera>>
) {
    if matches!(*display_mode, DisplayMode::Normal | DisplayMode::Debug) {
        return;
    }
    
    for player_transform in &players {
        gizmos.rect_2d(
            Isometry2d::from_translation(player_transform.translation.xy()), 
            Vec2::new(28. * TILE_SIZE, 15.5 * TILE_SIZE), 
            Color::srgb(0.0, 1.0, 0.0) // Green for Camera View
        );
    }
}

fn debug_generated_chunks(
    mut gizmos: Gizmos,
    display_mode: Res<DisplayMode>,
    world: Res<crate::world_generation::PhysicalWorld>
) {
    if matches!(*display_mode, DisplayMode::Normal | DisplayMode::Debug) {
        return;
    }
    
    // Abstracting out the math to make it cleaner and more performant
    let chunk_pixel_size = CHUNK_SIZE as f32 * TILE_SIZE;
    let offset = (chunk_pixel_size / 2.0) + (0.5 * TILE_SIZE);

    for chunk in world.iter_chunks() {
        let center_x = (chunk.0.x as f32 * chunk_pixel_size) + offset;
        let center_y = (chunk.0.y as f32 * chunk_pixel_size) + offset;

        gizmos.rect_2d(
            Isometry2d::from_translation(Vec2::new(center_x, center_y)),
            Vec2::splat(chunk_pixel_size),
            Color::srgb(1.0, 0.5, 0.0) // Orange to easily differentiate from the Camera View
        );
    }
}