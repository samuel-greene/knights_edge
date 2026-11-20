use crate::player::{IsMoving, IsSprinting, PlayerSpeed};
use bevy::prelude::*;

#[derive(Debug, Component, Clone, Copy, PartialEq, Default, Deref, DerefMut)]
pub struct AccumulatedInput {
    pub movement: Vec2,
}

#[derive(Component)]
#[require(AccumulatedInput)]
pub struct PlayerController;

pub fn accumulate_player_input(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    editor: Option<Res<crate::world_editor::WorldEditor>>,
    gamepads: Query<&Gamepad>,
    player: Single<
        (
            &mut AccumulatedInput,
            &mut crate::physics::Velocity,
            &PlayerSpeed,
            &mut IsSprinting,
            &mut IsMoving,
        ),
        With<PlayerController>,
    >,
) {
    let (mut input, mut velocity, movement_speed, mut is_sprinting, mut is_moving) =
        player.into_inner();
    if editor.is_some_and(|editor| editor.captures_keyboard()) {
        input.movement = Vec2::ZERO;
        velocity.0 = Vec2::ZERO;
        is_sprinting.0 = false;
        is_moving.0 = false;
        return;
    }
    let mut speed = movement_speed.0 * 16.0;

    // Read Keyboard Input
    let mut keyboard_movement = Vec2::ZERO;
    if keyboard_input.pressed(KeyCode::KeyW) || keyboard_input.pressed(KeyCode::ArrowUp) {
        keyboard_movement.y += 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyS) || keyboard_input.pressed(KeyCode::ArrowDown) {
        keyboard_movement.y -= 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyA) || keyboard_input.pressed(KeyCode::ArrowLeft) {
        keyboard_movement.x -= 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyD) || keyboard_input.pressed(KeyCode::ArrowRight) {
        keyboard_movement.x += 1.0;
    }

    // Read Gamepad Input
    let mut gamepad_movement = Vec2::ZERO;
    for gamepad in &gamepads {
        let x = gamepad.get(GamepadAxis::LeftStickX).unwrap_or(0.);
        let y = gamepad.get(GamepadAxis::LeftStickY).unwrap_or(0.);
        let stick_input = Vec2::new(x, y);
        if stick_input.length() > 0.1 {
            gamepad_movement = stick_input;
        }
    }

    // Combine and Apply Input
    let final_movement = if gamepad_movement.length() > 0.0 {
        gamepad_movement
    } else {
        keyboard_movement.normalize_or_zero()
    };

    input.movement = final_movement;

    // Hold F for debug traversal at twelve times the current terrain's
    // sprint speed; Shift does not multiply the boost a second time.
    let debug_boost = keyboard_input.pressed(KeyCode::KeyF);
    is_sprinting.0 = keyboard_input.pressed(KeyCode::ShiftLeft) || debug_boost;
    is_moving.0 = input.movement != Vec2::ZERO;

    if is_sprinting.0 {
        speed *= 1.8;
    }
    if debug_boost {
        speed *= 12.0;
    }
    // Directly set velocity for snappy control.
    // We override whatever physics friction did to us so movement feels completely tight.
    velocity.0 = input.movement.clamp_length_max(1.0) * speed;
}

pub fn clear_input(mut input: Single<&mut AccumulatedInput>) {
    **input = AccumulatedInput::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::Velocity;

    #[test]
    fn holding_f_is_twelve_times_sprint_and_releasing_restores_normal_speed() {
        for terrain_speed in [2.0, 4.0] {
            let mut app = App::new();
            app.init_resource::<ButtonInput<KeyCode>>()
                .add_systems(Update, accumulate_player_input);
            let player = app
                .world_mut()
                .spawn((
                    PlayerController,
                    Velocity::default(),
                    PlayerSpeed(terrain_speed),
                    IsSprinting(false),
                    IsMoving(false),
                ))
                .id();
            let sample = |app: &mut App, keys: &[KeyCode]| {
                let mut keyboard = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keyboard.reset_all();
                keyboard.press(KeyCode::KeyW);
                for key in keys {
                    keyboard.press(*key);
                }
                app.update();
                app.world().get::<Velocity>(player).unwrap().0.length()
            };
            let walk = sample(&mut app, &[]);
            let sprint = sample(&mut app, &[KeyCode::ShiftLeft]);
            let boost = sample(&mut app, &[KeyCode::KeyF]);
            assert!((sprint - walk * 1.8).abs() < 0.001);
            assert!((boost - sprint * 12.0).abs() < 0.001);
            assert!(app.world().get::<IsSprinting>(player).unwrap().0);
            let both = sample(&mut app, &[KeyCode::KeyF, KeyCode::ShiftLeft]);
            assert!((both - boost).abs() < 0.001);
            let diagonal = sample(&mut app, &[KeyCode::KeyF, KeyCode::KeyD]);
            assert!((diagonal - boost).abs() < 0.001);
            let released = sample(&mut app, &[]);
            assert!((released - walk).abs() < 0.001);
            assert!(!app.world().get::<IsSprinting>(player).unwrap().0);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyF);
            app.update();
            assert_eq!(app.world().get::<Velocity>(player).unwrap().0, Vec2::ZERO);
            assert!(!app.world().get::<IsMoving>(player).unwrap().0);
        }
    }
}
