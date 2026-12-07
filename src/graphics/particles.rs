//! Lightweight, camera-local weather particles.
//!
//! The particles are intentionally short lived and are emitted around the player,
//! so they do not accumulate as the world streams in and out.
use bevy::prelude::*;

use crate::{
    daycycle::DayCycle,
    graphics::weather::WeatherState,
    player::Player,
    sound::{PlaySound, SoundLocation},
    world_generation::FoliageType,
    world_rendering::YSort,
};

const PARTICLE_RADIUS: Vec2 = Vec2::new(210.0, 145.0);
const MAX_LEAVES: usize = 18;
const MAX_WIND_LINES: usize = 12;
const MAX_RAIN_SPLASHES: usize = 36;

#[derive(Resource, Default)]
pub struct ParticleEmission {
    leaf_timer: f32,
    bird_call_timer: f32,
    wind_timer: f32,
    splash_timer: f32,
}

#[derive(Component)]
pub struct FallingLeaf {
    velocity: Vec2,
    age: f32,
    lifetime: f32,
    rotation_speed: f32,
}

#[derive(Component)]
pub struct WindLine {
    velocity: Vec2,
    age: f32,
    lifetime: f32,
}

#[derive(Component)]
pub struct RainSplash {
    age: f32,
    lifetime: f32,
    max_width: f32,
}

fn around_player(player: Vec2) -> Vec2 {
    player
        + Vec2::new(
            (rand::random::<f32>() * 2.0 - 1.0) * PARTICLE_RADIUS.x,
            (rand::random::<f32>() * 2.0 - 1.0) * PARTICLE_RADIUS.y,
        )
}

fn particle_z() -> f32 {
    // Above terrain and actors, but beneath the fullscreen rain material.
    25.0
}

/// Emits leaves and occasional gust lines in a rectangle just outside / around the camera.
pub fn emit_ambient_particles(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    time: Res<Time>,
    day: Res<DayCycle>,
    mut emission: ResMut<ParticleEmission>,
    players: Query<&Transform, With<Player>>,
    foliage: Query<(&Transform, &FoliageType)>,
    leaves: Query<(), With<FallingLeaf>>,
    wind_lines: Query<(), With<WindLine>>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let Some(player) = players.iter().next() else {
        return;
    };
    let player_position = player.translation.xy();
    emission.leaf_timer += time.delta_secs();
    emission.wind_timer += time.delta_secs();
    emission.bird_call_timer += time.delta_secs();

    if emission.leaf_timer >= 0.32 && leaves.iter().count() < MAX_LEAVES {
        emission.leaf_timer = 0.0;
        let nearby_trees: Vec<_> = foliage
            .iter()
            .filter_map(|(transform, foliage_type)| {
                matches!(
                    foliage_type,
                    FoliageType::OakTree | FoliageType::BirchTree | FoliageType::SpruceTree
                )
                .then_some(transform)
            })
            .filter(|tree| {
                tree.translation.xy().distance_squared(player_position)
                    < PARTICLE_RADIUS.length_squared()
            })
            .collect();
        if nearby_trees.is_empty() {
            return;
        }
        let tree = nearby_trees[(rand::random::<u32>() as usize) % nearby_trees.len()];
        if emission.bird_call_timer >= 6.0 {
            emission.bird_call_timer = 0.0;
            let name = if (0.25..0.8).contains(&day.current_time) {
                "bird_chirp"
            } else {
                "owl_hoot"
            };
            sounds.write(PlaySound::spatial(
                name,
                tree.translation.xy() + Vec2::Y * 32.0,
                0.45,
            ));
        }
        let leaf_paths = [
            "textures/particles/leaf_green.png",
            "textures/particles/leaf_yellow.png",
            "textures/particles/leaf_orange.png",
            "textures/particles/leaf_red.png",
        ];
        let leaf_path = leaf_paths[(rand::random::<u32>() as usize) % leaf_paths.len()];
        // Foliage transforms are rooted at the base of each sprite. Start a leaf in the
        // canopy, so every leaf can be traced back to an actual nearby tree.
        let position = tree.translation.xy()
            + Vec2::new(
                -20.0 + rand::random::<f32>() * 40.0,
                24.0 + rand::random::<f32>() * 28.0,
            );
        // The source art is 8px; keep it near native size so leaves read as atmosphere,
        // rather than foreground objects.
        let scale = 0.45 + rand::random::<f32>() * 0.40;
        commands.spawn((
            FallingLeaf {
                velocity: Vec2::new(
                    3.0 + rand::random::<f32>() * 7.0,
                    -4.0 - rand::random::<f32>() * 5.0,
                ),
                age: 0.0,
                lifetime: 7.0 + rand::random::<f32>() * 4.0,
                rotation_speed: -2.0 + rand::random::<f32>() * 4.0,
            },
            Sprite {
                image: asset_server.load(leaf_path),
                color: Color::srgba(1.0, 1.0, 1.0, 0.60),
                ..default()
            },
            YSort,
            Transform::from_xyz(position.x, position.y, 0.0)
                .with_scale(Vec3::splat(scale))
                .with_rotation(Quat::from_rotation_z(
                    rand::random::<f32>() * std::f32::consts::TAU,
                )),
        ));
    }

    if emission.wind_timer >= 1.1 && wind_lines.iter().count() < MAX_WIND_LINES {
        emission.wind_timer = 0.0;
        sounds.write(PlaySound::new("wind_gust", SoundLocation::Global, 0.2));
        let position = around_player(player_position) + Vec2::new(-PARTICLE_RADIUS.x * 0.5, 0.0);
        commands.spawn((
            WindLine {
                velocity: Vec2::new(
                    100.0 + rand::random::<f32>() * 65.0,
                    -4.0 + rand::random::<f32>() * 8.0,
                ),
                age: 0.0,
                lifetime: 0.8 + rand::random::<f32>() * 0.5,
            },
            Sprite::from_color(
                Color::srgba(0.85, 0.94, 0.82, 0.30),
                Vec2::new(20.0 + rand::random::<f32>() * 24.0, 1.25),
            ),
            Transform::from_xyz(position.x, position.y, particle_z()),
        ));
    }
}

pub fn emit_rain_splashes(
    mut commands: Commands,
    time: Res<Time>,
    weather: Res<WeatherState>,
    mut emission: ResMut<ParticleEmission>,
    players: Query<&Transform, With<Player>>,
    splashes: Query<(), With<RainSplash>>,
) {
    if *weather != WeatherState::Raining {
        emission.splash_timer = 0.0;
        return;
    }
    let Some(player) = players.iter().next() else {
        return;
    };
    emission.splash_timer += time.delta_secs();

    // A few wider ripples each frame read as rain striking the terrain without obscuring it.
    while emission.splash_timer >= 0.045 && splashes.iter().count() < MAX_RAIN_SPLASHES {
        emission.splash_timer -= 0.045;
        let position = around_player(player.translation.xy());
        let width = 4.0 + rand::random::<f32>() * 7.0;
        commands.spawn((
            RainSplash {
                age: 0.0,
                lifetime: 0.34 + rand::random::<f32>() * 0.18,
                max_width: width,
            },
            Sprite::from_color(Color::srgba(0.72, 0.86, 1.0, 0.45), Vec2::new(width, 1.0)),
            Transform::from_xyz(position.x, position.y, 0.2),
        ));
    }
}

pub fn animate_weather_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut leaves: Query<
        (Entity, &mut FallingLeaf, &mut Transform, &mut Sprite),
        (Without<WindLine>, Without<RainSplash>),
    >,
    mut wind_lines: Query<
        (Entity, &mut WindLine, &mut Transform, &mut Sprite),
        (Without<FallingLeaf>, Without<RainSplash>),
    >,
    mut splashes: Query<
        (Entity, &mut RainSplash, &mut Transform, &mut Sprite),
        (Without<FallingLeaf>, Without<WindLine>),
    >,
) {
    let delta = time.delta_secs();
    for (entity, mut leaf, mut transform, mut sprite) in &mut leaves {
        leaf.age += delta;
        if leaf.age >= leaf.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        transform.translation += leaf.velocity.extend(0.0) * delta;
        transform.rotate_z(leaf.rotation_speed * delta);
        // Fade only at the end so leaves remain readable against the terrain.
        sprite
            .color
            .set_alpha(0.60 * ((leaf.lifetime - leaf.age) / 0.7).clamp(0.0, 1.0));
    }

    for (entity, mut wind, mut transform, mut sprite) in &mut wind_lines {
        wind.age += delta;
        if wind.age >= wind.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        transform.translation += wind.velocity.extend(0.0) * delta;
        let fade = (1.0 - wind.age / wind.lifetime)
            .min(wind.age / 0.15)
            .clamp(0.0, 1.0);
        sprite.color.set_alpha(0.30 * fade);
    }

    for (entity, mut splash, mut transform, mut sprite) in &mut splashes {
        splash.age += delta;
        if splash.age >= splash.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        let progress = splash.age / splash.lifetime;
        transform.scale.x = 0.35 + progress * 1.25;
        transform.scale.y = 1.0 - progress * 0.45;
        sprite.color.set_alpha((1.0 - progress) * 0.45);
        sprite.custom_size = Some(Vec2::new(splash.max_width, 1.0));
    }
}
