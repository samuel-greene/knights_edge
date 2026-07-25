use bevy::prelude::*;
use crate::player::{IsMoving, IsSprinting, PlayerSpeed};

#[derive(Debug, Component, Clone, Copy, PartialEq, Default, Deref, DerefMut)]
pub struct AccumulatedInput {
    pub movement: Vec2,
}

#[derive(Component)]
#[require(AccumulatedInput)]
pub struct PlayerController;

pub fn accumulate_player_input(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    player: Single<(
        &mut AccumulatedInput, 
        &mut crate::physics::Velocity, 
        &PlayerSpeed,
        &mut IsSprinting,
        &mut IsMoving,
    ), With<PlayerController>>,
) {
    let (mut input, mut velocity, movement_speed, mut is_sprinting, mut is_moving) = player.into_inner();
    let mut speed = movement_speed.0 * 16.0;

    // Read Keyboard Input
    let mut keyboard_movement = Vec2::ZERO;
    if keyboard_input.pressed(KeyCode::KeyW) || keyboard_input.pressed(KeyCode::ArrowUp) { keyboard_movement.y += 1.0; }
    if keyboard_input.pressed(KeyCode::KeyS) || keyboard_input.pressed(KeyCode::ArrowDown) { keyboard_movement.y -= 1.0; }
    if keyboard_input.pressed(KeyCode::KeyA) || keyboard_input.pressed(KeyCode::ArrowLeft) { keyboard_movement.x -= 1.0; }
    if keyboard_input.pressed(KeyCode::KeyD) || keyboard_input.pressed(KeyCode::ArrowRight) { keyboard_movement.x += 1.0; }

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

    is_sprinting.0 = keyboard_input.pressed(KeyCode::ShiftLeft);
    is_moving.0 = input.movement != Vec2::ZERO;

    if is_sprinting.0 {
        speed *= 1.8;
    }
    // Directly set velocity for snappy control.
    // We override whatever physics friction did to us so movement feels completely tight.
    velocity.0 = input.movement.clamp_length_max(1.0) * speed;
}

pub fn clear_input(mut input: Single<&mut AccumulatedInput>) {
    **input = AccumulatedInput::default();
}