use bevy::prelude::*;

// Kept out of the build schedule while fireflies are being redesigned.
#[allow(dead_code)]
mod insects;

pub struct CreaturePlugin;

impl Plugin for CreaturePlugin {
    fn build(&self, _app: &mut App) {
        // Firefly spawning and behavior are intentionally disabled until their
        // visual treatment is reworked. Their implementation remains available
        // in `insects` for that follow-up.
    }
}
