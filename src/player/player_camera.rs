use bevy::{post_process::effect_stack::Vignette, prelude::*};
use bevy_light_2d::prelude::*;
const CAMERA_DECAY_RATE: f32 = 3.5;
const CAMERA_ZOOM_SPEED: f32 = 1.5;
const MIN_CAMERA_SCALE: f32 = 0.125;
const MAX_CAMERA_SCALE: f32 = 1.0;
pub const VIGNETTE_INTENSITY: f32 = 0.6;

// Player Camera Marker Component
#[derive(Component)]
pub struct PlayerCamera {
    pub decay_rate: f32,
}
// #[derive(Component)]
// pub struct MiniMapCamera {
//     pub decay_rate: f32,
// }

// Systems
pub fn spawn_player_camera(
    mut commands: Commands,
) {
    // --- Camera entity ---
    let mut projection = OrthographicProjection::default_2d();
    projection.near = -1000.0;
    projection.far = 1000.0;
    projection.scale = 0.25;

    let lighting = Light2d::default();

    commands.spawn((
        Camera2d,
        lighting,
        PlayerCamera { decay_rate: CAMERA_DECAY_RATE },
        Projection::Orthographic(projection),
        Transform::default(),
        GlobalTransform::default(),
        Visibility::Visible,
        InheritedVisibility::default(),
        ViewVisibility::default(),
        Vignette {
            intensity: VIGNETTE_INTENSITY,
            ..Default::default()
        },
        IsDefaultUiCamera, // 1. Forces UI and debug tools to use the main fullscreen camera
    ));

    // Minimap camera
    // commands.spawn((
    //     Camera2d,
    //     MiniMapCamera { decay_rate: CAMERA_DECAY_RATE },
    //     Camera {
    //         order: 1,
    //         clear_color: ClearColorConfig::None, // 2. Prevents clearing the main camera output
    //         viewport: Some(Viewport {
    //             physical_position: UVec2::new(10, 10),
    //             physical_size: UVec2::new(200, 200),
    //             ..default()
    //         }),
    //         ..default()
    //     },
    //     Transform::from_xyz(0.0, 0.0, 0.0).with_scale(Vec3::splat(3.0)),
    //     // 3. Removed `Light2d::default()` to disable 2D lighting on the minimap pass
    // ));
}


/// Hold +/- to zoom; a smaller orthographic scale brings the world closer.
pub fn zoom_camera(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut cameras: Query<&mut Projection, With<PlayerCamera>>,
) {
    let zoom_in = keyboard_input.any_pressed([KeyCode::Equal, KeyCode::NumpadAdd]);
    let zoom_out = keyboard_input.any_pressed([KeyCode::Minus, KeyCode::NumpadSubtract]);
    let direction = i32::from(zoom_out) - i32::from(zoom_in);
    if direction == 0 {
        return;
    }
    let factor = (direction as f32 * CAMERA_ZOOM_SPEED * time.delta_secs()).exp();
    for mut projection in &mut cameras {
        if let Projection::Orthographic(projection) = &mut *projection {
            projection.scale = (projection.scale * factor).clamp(MIN_CAMERA_SCALE, MAX_CAMERA_SCALE);
        }
    }
}

// Systems
pub fn update_camera(
    mut main_cam: Single<(&mut Transform, &PlayerCamera)>,
    player: Single<&Transform, (With<crate::player::Player>, Without<PlayerCamera>)>,
    time: Res<Time>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
) {
    let player_pos = player.translation.truncate();

    // Update Main Camera
    let decay_rate = main_cam.1.decay_rate;
    let main_z = main_cam.0.translation.z;
    if keyboard_input.pressed(KeyCode::KeyF) {
        main_cam.0.translation = player_pos.extend(main_z);
        return;
    }
    main_cam.0.translation.smooth_nudge(&player_pos.extend(main_z), decay_rate, time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_boost_locks_camera_and_releasing_restores_smoothing() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time>()
            .add_systems(Update, update_camera);
        let player = app.world_mut().spawn((
            crate::player::Player,
            Transform::from_xyz(100.0, -200.0, 5.0),
        )).id();
        let camera = app.world_mut().spawn((
            PlayerCamera { decay_rate: CAMERA_DECAY_RATE },
            Transform::from_xyz(0.0, 0.0, 17.0),
        )).id();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyF);
        for position in [Vec2::new(100.0, -200.0), Vec2::new(3000.0, 1200.0)] {
            app.world_mut().get_mut::<Transform>(player).unwrap().translation = position.extend(5.0);
            app.update();
            assert_eq!(app.world().get::<Transform>(camera).unwrap().translation, position.extend(17.0));
        }
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::KeyF);
        app.world_mut().get_mut::<Transform>(player).unwrap().translation.x = 4000.0;
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
        app.update();
        let position = app.world().get::<Transform>(camera).unwrap().translation;
        assert!(position.x > 3000.0 && position.x < 4000.0);
        assert_eq!(position.y, 1200.0);
        assert_eq!(position.z, 17.0);
    }
}
