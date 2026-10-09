use bevy::prelude::*;
use bevy_spritesheet_animation::prelude::*;

use crate::{
    physics::Velocity,
    player::{IsMoving, IsSprinting},
};
// Adjust these imports to match your project's exact structure

pub struct AnimationPlugin;

impl Plugin for AnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                sync_facing_with_velocity,
                // sync_ai_sprint_state, // Added sync system
                animate_directional_entities,
            )
                .chain(),
        ); // Chain ensures AI syncs the state *before* animations process it
    }
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AnimationState {
    #[default]
    Locomotion,
    // Attacking,
    // Interacting,
    // Stunned,
    // Dead,
}

#[derive(Component, Debug)]
pub enum FacingDirection {
    North,
    South,
    East,
    West,
}

#[derive(Component, Clone)]
pub struct DirectionalAnimationSet {
    pub idle_down: Handle<Animation>,
    pub idle_up: Handle<Animation>,
    pub idle_right: Handle<Animation>,
    pub idle_left: Handle<Animation>,

    pub walk_down: Handle<Animation>,
    pub walk_up: Handle<Animation>,
    pub walk_right: Handle<Animation>,
    pub walk_left: Handle<Animation>,

    pub run_down: Handle<Animation>,
    pub run_up: Handle<Animation>,
    pub run_right: Handle<Animation>,
    pub run_left: Handle<Animation>,
}

pub fn sync_facing_with_velocity(mut query: Query<(&Velocity, &mut FacingDirection)>) {
    for (velocity, mut facing) in &mut query {
        if velocity.moving_left() {
            *facing = FacingDirection::West;
        } else if velocity.moving_right() {
            *facing = FacingDirection::East;
        } else if velocity.moving_up() {
            *facing = FacingDirection::North;
        } else if velocity.moving_down() {
            *facing = FacingDirection::South;
        }
    }
}

/// Synchronizes the AI's current Task with their Sprinting state.
// pub fn sync_ai_sprint_state(
//     mut query: Query<(&Task, &mut IsSprinting)>,
// ) {
//     for (task, mut sprinting) in &mut query {
//         // If the AI is performing a task that requires running, set sprinting to true.
//         // Task::Rush is also included here as it serves a similar high-speed purpose during combat.
//         sprinting.0 = matches!(*task, Task::RunTo | Task::Rush | Task::Chase);
//     }
// }

pub fn animate_directional_entities(
    mut query: Query<(
        &FacingDirection,
        &AnimationState,
        &DirectionalAnimationSet,
        &IsSprinting, // Pull in our new component optionally
        &IsMoving,
        &mut SpritesheetAnimation,
    )>,
) {
    for (facing, anim_state, anim_set, is_sprinting, is_moving, mut sprite_anim) in &mut query {
        if *anim_state != AnimationState::Locomotion {
            continue;
        }

        // Check if the entity is physically moving to avoid running animations against walls
        let target_anim = match (is_moving.0, is_sprinting.0, &facing) {
            // Running
            (true, true, FacingDirection::West) => &anim_set.run_left,
            (true, true, FacingDirection::East) => &anim_set.run_right,
            (true, true, FacingDirection::North) => &anim_set.run_up,
            (true, true, FacingDirection::South) => &anim_set.run_down,

            // Walking
            (true, false, FacingDirection::West) => &anim_set.walk_left,
            (true, false, FacingDirection::East) => &anim_set.walk_right,
            (true, false, FacingDirection::North) => &anim_set.walk_up,
            (true, false, FacingDirection::South) => &anim_set.walk_down,

            // Idle (Ignores run state entirely)
            (false, _, FacingDirection::West) => &anim_set.idle_left,
            (false, _, FacingDirection::East) => &anim_set.idle_right,
            (false, _, FacingDirection::North) => &anim_set.idle_up,
            (false, _, FacingDirection::South) => &anim_set.idle_down,
        };

        if &sprite_anim.animation != target_anim {
            sprite_anim.switch(target_anim.clone());
        }
    }
}
