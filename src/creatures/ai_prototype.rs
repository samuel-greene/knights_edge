//! Throwaway headless walkthrough of the actual ECS scheduler.
//! Run with `cargo run --locked -- --creature-ai-prototype`.

use bevy::prelude::*;

use super::{CreaturePlugin, ai::*, deer};
use crate::{daycycle::DayCycle, physics::PhysicalTranslation};

pub fn run() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(DayCycle::default())
        .add_plugins(CreaturePlugin);
    let deer: Vec<_> = [0.0, 24.0, 28.0]
        .into_iter()
        .map(|x| {
            app.world_mut()
                .spawn((
                    deer::definition().ai,
                    deer::schedule(),
                    PhysicalTranslation(Vec2::new(x, 0.0)),
                ))
                .id()
        })
        .collect();
    let wolf = app
        .world_mut()
        .spawn((
            Predator {
                prey_species: vec![deer::SPECIES],
            },
            PhysicalTranslation(Vec2::new(-1000.0, 0.0)),
        ))
        .id();

    println!("Creature AI prototype: three deer, one predator; states only.");
    for (label, hour, minute, day, predator_x, available) in [
        ("Before waking", 6, 0, 0, -1000.0, true),
        ("Wake", 7, 0, 0, -1000.0, true),
        ("Forage", 8, 0, 0, -1000.0, true),
        ("Rest", 12, 0, 0, -1000.0, true),
        ("Wander", 14, 0, 0, -1000.0, true),
        (
            "Mate: nearest two pair, third waits",
            15,
            0,
            0,
            -1000.0,
            true,
        ),
        ("Predator approaching", 16, 0, 0, -100.0, true),
        ("Predator close", 16, 30, 0, -24.0, true),
        ("Threat gone: resume mating", 17, 0, 0, -1000.0, true),
        ("All mates unavailable", 17, 30, 0, -1000.0, false),
        ("Sleep begins", 19, 30, 0, -1000.0, true),
        ("Predator interrupts sleep", 20, 0, 0, -24.0, true),
        ("Threat gone after midnight", 0, 0, 1, -1000.0, true),
        ("Next morning", 7, 0, 1, -1000.0, true),
    ] {
        {
            let mut clock = app.world_mut().resource_mut::<DayCycle>();
            clock.current_time = (hour * 60 + minute) as f32 / 1440.0;
            clock.day = day;
        }
        app.world_mut()
            .get_mut::<PhysicalTranslation>(wolf)
            .unwrap()
            .0
            .x = predator_x;
        for &entity in &deer {
            app.world_mut()
                .get_mut::<CreatureAi>(entity)
                .unwrap()
                .mating_available = available;
        }
        app.update();
        println!("\nDay {} {hour:02}:{minute:02} — {label}", day + 1);
        for (i, &entity) in deer.iter().enumerate() {
            println!(
                "  Deer {} ({entity:?}): {:?}",
                i + 1,
                app.world().get::<CreatureAiState>(entity).unwrap()
            );
        }
    }
}
