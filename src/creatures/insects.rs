use bevy::prelude::*;
use bevy_light_2d::light::PointLight2d;

use crate::{
    daycycle::DayCycle,
    physics::{PhysicsObject, Velocity},
    player::Player,
    world_generation::FoliageType,
};

#[derive(Resource, Default)]
pub struct ParticleCreatureCount(i32);

#[derive(Component)]
pub struct ParticleCreature;

const FIRE_FLY_TARGET_INTENSITY: f32 = 2.5;
const FIRE_FLY_MIN_SPAWN_DISTANCE: f32 = 16.0 * 5.0;
const FIRE_FLY_FLEE_DISTANCE: f32 = 48.0;
const FIRE_FLY_FLEE_SPEED: f32 = 45.0;
const FIRE_FLY_WANDER_INTERVAL_SECONDS: f32 = 0.8;
const FIRE_FLY_LIFETIME_SECONDS: f32 = 10.0;
const FIRE_FLY_SPAWN_FADE_SECONDS: f32 = 0.5;
const FIRE_FLY_DESPAWN_FADE_SECONDS: f32 = 0.5;

#[derive(Component)]
pub struct FireFly {
    age: f32,
    max_age: f32,
    current_intensity: f32,
    flicker_phase: f32,
    despawning: bool,
    wander_timer: f32,
    wander_velocity: Vec2,
}

impl FireFly {
    fn new() -> Self {
        Self {
            age: 0.0,
            max_age: FIRE_FLY_LIFETIME_SECONDS,
            current_intensity: 0.0,
            flicker_phase: rand::random::<f32>() * std::f32::consts::TAU,
            despawning: false,
            wander_timer: 0.0,
            wander_velocity: Vec2::ZERO,
        }
    }
}

fn is_night(current_time: f32) -> bool {
    current_time < 0.2 || current_time > 0.8
}

pub fn spawn_fire_flys_on_bushes(
    mut commands: Commands,
    mut particle_creature_count: ResMut<ParticleCreatureCount>,
    player_pos: Single<&Transform, With<Player>>,
    day_cycle: Res<DayCycle>,
    bushes: Query<&Transform, With<FoliageType>>,
) {
    if !is_night(day_cycle.current_time) {
        return;
    }

    info!("Found {:?} bushes", bushes.count());
    info!("There are {:?} fireflys", particle_creature_count.0);

    let player_transform = player_pos.into_inner();
    let min_spawn_distance_sq = FIRE_FLY_MIN_SPAWN_DISTANCE * FIRE_FLY_MIN_SPAWN_DISTANCE;
    let mut sorted_bushes: Vec<_> = bushes.iter().collect();
    sorted_bushes.sort_by(|a, b| {
        let dist_a = player_transform.translation.distance_squared(a.translation);
        let dist_b = player_transform.translation.distance_squared(b.translation);

        dist_a
            .partial_cmp(&dist_b)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut i = 0;
    for bush in sorted_bushes {
        let spawn_position = bush.translation + Vec3::new(rand::random::<f32>() * 8.0, rand::random::<f32>() * 8.0, 0.0);
        if player_transform.translation.distance_squared(spawn_position) < min_spawn_distance_sq {
            continue;
        }

        while i < 1 && particle_creature_count.0 < 10 {
            i += 1;
            particle_creature_count.0 += 1;
            commands.spawn((
                FireFly::new(),
                ParticleCreature,
                Transform::from_translation(spawn_position),
                PhysicsObject,
                PointLight2d {
                    intensity: 0.0,
                    radius: 120.0,
                    falloff: 2000.0,
                    cast_shadows: false,
                    color: Color::srgb(0.9, 0.85, 0.2),
                    ..default()
                },
            ));
        }
    }
}

pub fn despawn_distant_particle_creatures(
    mut commands: Commands,
    mut particle_creature_count: ResMut<ParticleCreatureCount>,
    player_pos: Single<&Transform, With<Player>>,
    query: Query<(Entity, &Transform), With<ParticleCreature>>,
) {
    const PARTICLE_CREATURE_DESPAWN_DISTANCE: f32 = 500.0;
    let player_translation = player_pos.into_inner().translation;
    let max_distance_sq = PARTICLE_CREATURE_DESPAWN_DISTANCE * PARTICLE_CREATURE_DESPAWN_DISTANCE;

    for (entity, transform) in query.iter() {
        if player_translation.distance_squared(transform.translation) > max_distance_sq {
            commands.entity(entity).despawn();
            particle_creature_count.0 = particle_creature_count.0.saturating_sub(1);
        }
    }
}

pub fn animate_fire_flys(
    time: Res<Time>,
    mut commands: Commands,
    mut particle_creature_count: ResMut<ParticleCreatureCount>,
    mut query: Query<(Entity, &mut FireFly, &mut PointLight2d), With<ParticleCreature>>,
) {
    for (entity, mut firefly, mut light) in query.iter_mut() {
        firefly.age += time.delta_secs();

        if !firefly.despawning && firefly.age >= firefly.max_age {
            firefly.despawning = true;
        }

        if firefly.despawning {
            firefly.current_intensity = (firefly.current_intensity
                - (FIRE_FLY_TARGET_INTENSITY / FIRE_FLY_DESPAWN_FADE_SECONDS) * time.delta_secs())
                .max(0.0);
        } else if firefly.age <= FIRE_FLY_SPAWN_FADE_SECONDS {
            let fade_progress = firefly.age / FIRE_FLY_SPAWN_FADE_SECONDS;
            firefly.current_intensity = FIRE_FLY_TARGET_INTENSITY * fade_progress;
        } else {
            firefly.current_intensity = FIRE_FLY_TARGET_INTENSITY;
        }

        let flicker = 0.7 + ((time.elapsed_secs() * 8.0 + firefly.flicker_phase).sin() * 0.35 + 0.15);
        light.intensity = firefly.current_intensity * flicker;

        if firefly.despawning && firefly.current_intensity <= 0.01 {
            commands.entity(entity).despawn();
            particle_creature_count.0 = particle_creature_count.0.saturating_sub(1);
        }
    }
}

pub fn move_fire_flys(
    time: Res<Time>,
    player_pos: Single<&Transform, With<Player>>,
    mut query: Query<(&Transform, &mut Velocity, &mut FireFly)>,
) {
    let player_position = player_pos.into_inner().translation.xy();
    let flee_distance_squared = FIRE_FLY_FLEE_DISTANCE * FIRE_FLY_FLEE_DISTANCE;

    for (transform, mut velocity, mut firefly) in &mut query {
        firefly.wander_timer -= time.delta_secs();
        if firefly.wander_timer <= 0.0 {
            firefly.wander_velocity = Vec2::new(
                rand::random::<f32>() * 30.0 - 15.0,
                rand::random::<f32>() * 30.0 - 15.0,
            );
            firefly.wander_timer = FIRE_FLY_WANDER_INTERVAL_SECONDS;
        }

        let away_from_player = transform.translation.xy() - player_position;
        if away_from_player.length_squared() < flee_distance_squared {
            velocity.0 = away_from_player.normalize_or_zero() * FIRE_FLY_FLEE_SPEED;
        } else {
            velocity.0 = firefly.wander_velocity;
        }
    }
}