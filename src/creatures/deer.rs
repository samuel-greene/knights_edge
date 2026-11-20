//! Example herbivore: daily berry foraging, wandering, and mating.
use super::{ai::*, animation::*, definition::*};
use bevy::{prelude::*, sprite::Anchor};

pub const SPECIES: Species = Species("deer");

pub static ANIMATIONS: AnimalAnimationSet = AnimalAnimationSet {
    frame_size: UVec2::new(32, 32),
    rows: [
        CardinalDirection::South,
        CardinalDirection::North,
        CardinalDirection::West,
        CardinalDirection::East,
    ],
    clips: &[
        (
            AnimalAnimation::Idle,
            SheetClip {
                image: "animations/deer/deer_idle.png",
                columns: 4,
                fps: 5.0,
                playback: Playback::Loop,
            },
        ),
        (
            AnimalAnimation::Walk,
            SheetClip {
                image: "animations/deer/deer_walk.png",
                columns: 6,
                fps: 8.0,
                playback: Playback::Loop,
            },
        ),
        (
            AnimalAnimation::Run,
            SheetClip {
                image: "animations/deer/deer_run.png",
                columns: 6,
                fps: 12.0,
                playback: Playback::Loop,
            },
        ),
        (
            AnimalAnimation::Hurt,
            SheetClip {
                image: "animations/deer/deer_hurt.png",
                columns: 4,
                fps: 10.0,
                playback: Playback::Once,
            },
        ),
        (
            AnimalAnimation::Death,
            SheetClip {
                image: "animations/deer/deer_death.png",
                columns: 7,
                fps: 8.0,
                playback: Playback::HoldLastFrame,
            },
        ),
    ],
};

pub fn schedule() -> DailySchedule {
    use DailyTask::*;
    DailySchedule::new(vec![
        ScheduleEntry::at(7, 0, Wake),
        ScheduleEntry::at(8, 0, Forage),
        ScheduleEntry::at(12, 0, Rest),
        ScheduleEntry::at(14, 0, Wander),
        ScheduleEntry::at(15, 0, AttemptMate),
        ScheduleEntry::at(19, 30, Sleep),
    ])
}

pub fn definition() -> CreatureDefinition {
    CreatureDefinition {
        name: "Deer",
        ai: CreatureAi::new(SPECIES),
        schedule: schedule(),
        behavior: BehaviorSettings {
            walk_speed: 24.0,
            flee_speed: 64.0,
            water_avoidance: 8.0,
            forage_radius: 384.0,
            harvest_seconds: 1.25,
            ..Default::default()
        },
        appearance: CreatureAppearance {
            movement_dust: Some(crate::graphics::particle_effects::MovementDustEmitter::default()),
            animations: Some(&ANIMATIONS),
            size: 32.0,
            label_height: 37.0,
            ..default()
        },
        predator: None,
        sprite_anchor: Anchor(Vec2 { x: 0.0, y: -0.3 })
    }
}
