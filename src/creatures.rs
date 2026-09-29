use std::time::Duration;

use bevy::{prelude::*, time::common_conditions::on_timer};

mod insects;

pub struct CreaturePlugin;

impl Plugin for CreaturePlugin {
    fn build(&self, app: &mut App) {
        app
            .init_resource::<insects::ParticleCreatureCount>()
            // .add_systems(Startup, (
            // ))
            .add_systems(Update, (
                insects::move_fire_flys.run_if(on_timer(Duration::from_secs_f32(0.4))),
                insects::animate_fire_flys.run_if(on_timer(Duration::from_secs_f32(0.1))),
                insects::despawn_distant_particle_creatures.run_if(on_timer(Duration::from_secs(1))),
                insects::spawn_fire_flys_on_bushes.run_if(on_timer(Duration::from_secs(4)))
            ));
    }
}