use bevy::prelude::*;
use bevy_spritesheet_animation::prelude::*;

use crate::{
    physics::Velocity,
    player::{IsMoving, IsSprinting, PlayerVisuals},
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

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacingDirection {
    North,
    NorthEast,
    South,
    SouthEast,
    East,
    SouthWest,
    West,
    NorthWest,
}

impl FacingDirection {
    pub fn as_vec2(self) -> Vec2 {
        match self {
            Self::North => Vec2::Y,
            Self::NorthEast => Vec2::new(1.0, 1.0).normalize(),
            Self::East => Vec2::X,
            Self::SouthEast => Vec2::new(1.0, -1.0).normalize(),
            Self::South => Vec2::NEG_Y,
            Self::SouthWest => Vec2::new(-1.0, -1.0).normalize(),
            Self::West => Vec2::NEG_X,
            Self::NorthWest => Vec2::new(-1.0, 1.0).normalize(),
        }
    }

    pub fn as_ivec2(self) -> IVec2 {
        self.as_vec2().round().as_ivec2()
    }
}

#[derive(Component, Clone)]
pub struct DirectionalAnimationSet {
    pub idle_down: Handle<Animation>,
    pub idle_up: Handle<Animation>,
    pub idle_right: Handle<Animation>,
    pub idle_left: Handle<Animation>,
    pub idle_down_right: Handle<Animation>,
    pub idle_down_left: Handle<Animation>,
    pub idle_up_right: Handle<Animation>,
    pub idle_up_left: Handle<Animation>,

    pub walk_down: Handle<Animation>,
    pub walk_up: Handle<Animation>,
    pub walk_right: Handle<Animation>,
    pub walk_left: Handle<Animation>,
    pub walk_down_right: Handle<Animation>,
    pub walk_down_left: Handle<Animation>,
    pub walk_up_right: Handle<Animation>,
    pub walk_up_left: Handle<Animation>,

    pub run_down: Handle<Animation>,
    pub run_up: Handle<Animation>,
    pub run_right: Handle<Animation>,
    pub run_left: Handle<Animation>,
    pub run_down_right: Handle<Animation>,
    pub run_down_left: Handle<Animation>,
    pub run_up_right: Handle<Animation>,
    pub run_up_left: Handle<Animation>,
}

pub fn sync_facing_with_velocity(mut query: Query<(&Velocity, &mut FacingDirection)>) {
    for (velocity, mut facing) in &mut query {
        let direction = velocity.0.normalize_or_zero();
        if direction == Vec2::ZERO {
            continue;
        }

        // Treat the 45° sectors between cardinal directions as their own facings.
        // This retains cardinal sprites when movement is within 22.5° of an axis.
        let diagonal_threshold = 0.414_213_57; // tan(22.5°)
        let x = direction.x;
        let y = direction.y;
        *facing = if x.abs() <= y.abs() * diagonal_threshold {
            if y > 0.0 {
                FacingDirection::North
            } else {
                FacingDirection::South
            }
        } else if y.abs() <= x.abs() * diagonal_threshold {
            if x > 0.0 {
                FacingDirection::East
            } else {
                FacingDirection::West
            }
        } else {
            match (x > 0.0, y > 0.0) {
                (true, true) => FacingDirection::NorthEast,
                (true, false) => FacingDirection::SouthEast,
                (false, true) => FacingDirection::NorthWest,
                (false, false) => FacingDirection::SouthWest,
            }
        };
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
    query: Query<(
        Entity,
        &FacingDirection,
        &AnimationState,
        &DirectionalAnimationSet,
        &IsSprinting, // Pull in our new component optionally
        &IsMoving,
        Option<&PlayerVisuals>,
    )>,
    mut animations: Query<&mut SpritesheetAnimation>,
) {
    for (entity, facing, anim_state, anim_set, is_sprinting, is_moving, visuals) in &query {
        if *anim_state != AnimationState::Locomotion {
            continue;
        }
        let sprite = visuals.map_or(entity, |visuals| visuals.sprite);
        let Ok(mut sprite_anim) = animations.get_mut(sprite) else {
            continue;
        };

        // Check if the entity is physically moving to avoid running animations against walls
        let target_anim = match (is_moving.0, is_sprinting.0, &facing) {
            // Running
            (true, true, FacingDirection::West) => &anim_set.run_left,
            (true, true, FacingDirection::East) => &anim_set.run_right,
            (true, true, FacingDirection::North) => &anim_set.run_up,
            (true, true, FacingDirection::South) => &anim_set.run_down,
            (true, true, FacingDirection::NorthEast) => &anim_set.run_up_right,
            (true, true, FacingDirection::NorthWest) => &anim_set.run_up_left,
            (true, true, FacingDirection::SouthEast) => &anim_set.run_down_right,
            (true, true, FacingDirection::SouthWest) => &anim_set.run_down_left,

            // Walking
            (true, false, FacingDirection::West) => &anim_set.walk_left,
            (true, false, FacingDirection::East) => &anim_set.walk_right,
            (true, false, FacingDirection::North) => &anim_set.walk_up,
            (true, false, FacingDirection::South) => &anim_set.walk_down,
            (true, false, FacingDirection::NorthEast) => &anim_set.walk_up_right,
            (true, false, FacingDirection::NorthWest) => &anim_set.walk_up_left,
            (true, false, FacingDirection::SouthEast) => &anim_set.walk_down_right,
            (true, false, FacingDirection::SouthWest) => &anim_set.walk_down_left,

            // Idle (Ignores run state entirely)
            (false, _, FacingDirection::West) => &anim_set.idle_left,
            (false, _, FacingDirection::East) => &anim_set.idle_right,
            (false, _, FacingDirection::North) => &anim_set.idle_up,
            (false, _, FacingDirection::South) => &anim_set.idle_down,
            (false, _, FacingDirection::NorthEast) => &anim_set.idle_up_right,
            (false, _, FacingDirection::NorthWest) => &anim_set.idle_up_left,
            (false, _, FacingDirection::SouthEast) => &anim_set.idle_down_right,
            (false, _, FacingDirection::SouthWest) => &anim_set.idle_down_left,
        };

        if &sprite_anim.animation != target_anim {
            sprite_anim.switch(target_anim.clone());
        }
    }
}
