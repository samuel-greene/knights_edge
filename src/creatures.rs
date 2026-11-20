use bevy::prelude::*;

pub mod ai;
pub mod ai_prototype;
pub mod animation;
pub mod behavior;
pub mod bear;
pub mod deer;
pub mod definition;
mod demo;
mod pathfinding;

// Kept out of the build schedule while fireflies are being redesigned.
#[allow(dead_code)]
mod insects;

pub struct CreaturePlugin;

impl Plugin for CreaturePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ai::CreatureAiStateChanged>().add_systems(
            Update,
            ai::update_creature_ai.after(crate::daycycle::update_day_cycle),
        );
        // Firefly spawning and behavior are intentionally disabled until their
        // visual treatment is reworked. Their implementation remains available
        // in `insects` for that follow-up.
    }
}

/// World behavior is separate so the headless scheduler walkthrough stays small.
pub struct CreatureWorldPlugin;

impl Plugin for CreatureWorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(animation::AnimalAnimationPlugin)
            .init_resource::<behavior::NavigationObstacles>()
            .add_systems(Update, (
                demo::spawn_demo_creatures.run_if(crate::world_generation::world_has_demo_props),
                behavior::refresh_obstacles,
                behavior::plan_creature_actions,
                behavior::harvest_at_destination,
                behavior::sync_creature_visuals,
            ).chain()
                .after(ai::update_creature_ai)
                .before(crate::foliage::harvest_berry_bushes)
                .before(crate::world_rendering::systems::y_sort_system)
                .run_if(crate::world_generation::world_is_ready))
            .add_systems(FixedUpdate, behavior::follow_paths.run_if(crate::world_generation::world_is_ready));
    }
}
