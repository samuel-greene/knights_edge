//! Example predator: hunts deer throughout its daytime activity periods.
use bevy::{prelude::*, sprite::Anchor};

use super::{ai::*, deer, definition::*};

pub const SPECIES: Species = Species("bear");

pub fn schedule() -> DailySchedule {
    use DailyTask::*;
    DailySchedule::new(vec![
        ScheduleEntry::at(7, 0, Wake),
        ScheduleEntry::at(8, 0, Hunt),
        ScheduleEntry::at(12, 0, Hunt),
        ScheduleEntry::at(14, 0, Hunt),
        ScheduleEntry::at(15, 0, Hunt),
        ScheduleEntry::at(19, 30, Sleep),
    ])
}

pub fn definition() -> CreatureDefinition {
    CreatureDefinition {
        name: "Bear",
        ai: CreatureAi::new(SPECIES),
        schedule: schedule(),
        behavior: BehaviorSettings {
            walk_speed: 36.0,
            flee_speed: 64.0,
            water_avoidance: 4.0,
            hunt_radius: 640.0,
            ..default()
        },
        appearance: CreatureAppearance {
            size: 22.0,
            tint: Color::srgb(0.8, 0.55, 0.4),
            label_tint: Color::srgb(1.0, 0.65, 0.4),
            label_height: 29.0,
            ..default()
        },
        predator: Some(Predator {
            prey_species: vec![deer::SPECIES],
        }),
        sprite_anchor: Anchor::BOTTOM_CENTER
    }
}
