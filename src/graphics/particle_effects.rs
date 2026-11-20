//! Reusable Hanabi burst effects. Systems emit `SpawnParticles` messages;
//! presets own the GPU definition, textures, and automatic cleanup duration.
mod water_vapor;

use std::{collections::HashMap, time::Duration};

use bevy::prelude::*;
use bevy_hanabi::{Gradient, prelude::*};

use crate::{
    physics::PhysicalTranslation,
    world_control::world_to_int_tile,
    world_generation::{PhysicalWorld, TileType, world_is_ready},
    world_rendering::{
        YSortOffset,
        systems::{y_sort_pivot, y_sort_z},
    },
};

const DUST_TEXTURE: &str = "particles/dust_particle.png";
const DUST_OPACITY: f32 = 0.30;
const DUST_MAX_LIFETIME: f32 = 0.6;
const DUST_RUN_INTERVAL: f32 = 0.27;
const DUST_WALK_INTERVAL: f32 = 0.56;
const DUST_DRAG: f32 = 5.0;
const MAX_ACTIVE_BURSTS: usize = 64;
/// Optional Vec3 property used by presets that inherit the source's velocity.
pub const INITIAL_VELOCITY_PROPERTY: &str = "initial_velocity";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParticleKind {
    Dust,
    WaterVapor,
    /// Register additional presets without changing the spawning systems.
    Custom(&'static str),
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SpawnParticles {
    pub kind: ParticleKind,
    /// World position, normally the feet or impact position of an actor.
    pub position: Vec2,
    pub velocity: Vec2,
    pub sort_depth: Option<f32>,
}

impl SpawnParticles {
    pub fn new(kind: ParticleKind, position: Vec2) -> Self {
        Self {
            kind,
            position,
            velocity: Vec2::ZERO,
            sort_depth: None,
        }
    }

    pub fn dust(position: Vec2) -> Self {
        Self::new(ParticleKind::Dust, position)
    }

    pub fn water_vapor(position: Vec2) -> Self {
        Self::new(ParticleKind::WaterVapor, position)
    }

    pub fn with_velocity(mut self, velocity: Vec2) -> Self {
        self.velocity = velocity;
        self
    }

    pub fn with_sort_depth(mut self, depth: f32) -> Self {
        self.sort_depth = Some(depth);
        self
    }
}

/// A one-shot GPU effect. Duration must include its emission period and the
/// longest particle lifetime; allow a little extra time for initial setup.
pub struct ParticlePreset {
    pub effect: Handle<EffectAsset>,
    pub images: Vec<Handle<Image>>,
    pub duration: Duration,
}

#[derive(Resource, Default)]
pub struct ParticleEffects {
    presets: HashMap<ParticleKind, ParticlePreset>,
}

impl ParticleEffects {
    pub fn register(&mut self, kind: ParticleKind, preset: ParticlePreset) {
        self.presets.insert(kind, preset);
    }
}

#[derive(Component)]
struct ParticleBurst(Timer);

/// Attach to any actor and supply MovementDustMotion from its movement system.
#[derive(Component, Debug, Clone)]
#[require(MovementDustMotion)]
pub struct MovementDustEmitter {
    pub walk_interval: f32,
    pub run_interval: f32,
    /// Render-world offset from the actor's feet.
    pub foot_offset: Vec2,
    pub direction_offset: f32,
    pub velocity_inheritance: f32,
    cooldown: f32,
}

impl Default for MovementDustEmitter {
    fn default() -> Self {
        Self {
            walk_interval: DUST_WALK_INTERVAL,
            run_interval: DUST_RUN_INTERVAL,
            foot_offset: Vec2::new(0.0, -3.0),
            direction_offset: 3.0,
            velocity_inheritance: 1.0,
            cooldown: 0.0,
        }
    }
}

/// Render-world movement input. Zero velocity disables emission.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct MovementDustMotion {
    pub velocity: Vec2,
    pub running: bool,
}

pub struct ParticleEffectsPlugin;

impl Plugin for ParticleEffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(HanabiPlugin)
            .init_resource::<ParticleEffects>()
            .init_resource::<water_vapor::WaterVaporEmitter>()
            .add_message::<SpawnParticles>()
            .add_systems(Startup, setup_particle_effects)
            .add_systems(
                Update,
                (
                    cleanup_particle_effects,
                    emit_movement_dust
                        .run_if(world_is_ready)
                        .after(crate::player::sync_player_dust_motion)
                        .after(crate::creatures::behavior::sync_creature_visuals),
                    water_vapor::emit_water_vapor.run_if(world_is_ready),
                    water_vapor::sync_creek_audio,
                    spawn_particle_effects,
                )
                    .chain(),
            );
    }
}

fn dust_color_gradient() -> Gradient<Vec4> {
    let mut colors = Gradient::new();
    colors.add_key(0.0, Vec4::new(1.0, 1.0, 1.0, DUST_OPACITY));
    colors.add_key(0.25, Vec4::new(1.0, 1.0, 1.0, DUST_OPACITY));
    colors.add_key(1.0, Vec4::new(1.0, 1.0, 1.0, 0.0));
    colors
}

fn dust_effect() -> EffectAsset {
    let writer = ExprWriter::new();
    let init_age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0).expr());
    let lifetime =
        writer.rand(ScalarType::Float) * writer.lit(0.2) + writer.lit(DUST_MAX_LIFETIME - 0.2);
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, lifetime.expr());
    let init_position = SetPositionCircleModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        axis: writer.lit(Vec3::Z).expr(),
        radius: writer.lit(1.5).expr(),
        dimension: ShapeDimension::Volume,
    };
    let inherited_velocity = writer.add_property(INITIAL_VELOCITY_PROPERTY, Vec3::ZERO.into());
    let init_velocity =
        SetAttributeModifier::new(Attribute::VELOCITY, writer.prop(inherited_velocity).expr());
    let drag = LinearDragModifier::new(writer.lit(DUST_DRAG).expr());
    let size = writer.rand(ScalarType::Float) * writer.lit(6.0) + writer.lit(10.0);
    let init_size = SetAttributeModifier::new(Attribute::SIZE, size.expr());
    let grow_size = SetAttributeModifier::new(
        Attribute::SIZE,
        (writer.attr(Attribute::SIZE) + writer.delta_time() * writer.lit(10.0)).expr(),
    );
    // Keep the angle stable over each puff's lifetime rather than jittering
    // with a fresh random rotation every frame (about +/-17 degrees).
    let angle = writer.rand(ScalarType::Float) * writer.lit(0.6) - writer.lit(0.3);
    let init_angle = SetAttributeModifier::new(Attribute::F32_0, angle.expr());
    let rotation = writer.attr(Attribute::F32_0).expr();
    let texture_slot = writer.lit(0u32).expr();
    let mut module = writer.finish();
    module.add_texture_slot("dust");

    EffectAsset::new(8, SpawnerSettings::once(3.0.into()), module)
        .with_name("Movement dust")
        .with_alpha_mode(bevy_hanabi::AlphaMode::Blend)
        .with_simulation_space(SimulationSpace::Global)
        .with_simulation_condition(SimulationCondition::Always)
        .init(init_age)
        .init(init_lifetime)
        .init(init_position)
        .init(init_velocity)
        .init(init_size)
        .init(init_angle)
        .update(drag)
        .update(grow_size)
        .render(ColorOverLifetimeModifier::new(dust_color_gradient()))
        .render(OrientModifier::new(OrientMode::ParallelCameraDepthPlane).with_rotation(rotation))
        .render(ParticleTextureModifier {
            texture_slot,
            sample_mapping: ImageSampleMapping::Modulate,
        })
}

fn setup_particle_effects(
    asset_server: Res<AssetServer>,
    mut assets: ResMut<Assets<EffectAsset>>,
    mut presets: ResMut<ParticleEffects>,
) {
    presets.register(
        ParticleKind::Dust,
        ParticlePreset {
            effect: assets.add(dust_effect()),
            images: vec![asset_server.load(DUST_TEXTURE)],
            duration: Duration::from_secs_f32(DUST_MAX_LIFETIME + 0.3),
        },
    );
    presets.register(
        ParticleKind::WaterVapor,
        ParticlePreset {
            effect: assets.add(water_vapor::effect()),
            images: vec![asset_server.load(water_vapor::TEXTURE)],
            duration: Duration::from_secs_f32(water_vapor::MAX_LIFETIME + 0.3),
        },
    );
}

fn spawn_particle_effects(
    mut commands: Commands,
    mut requests: MessageReader<SpawnParticles>,
    presets: Res<ParticleEffects>,
    bursts: Query<(), With<ParticleBurst>>,
) {
    let mut active = bursts.iter().count();
    for request in requests.read() {
        if active >= MAX_ACTIVE_BURSTS
            || !request.position.is_finite()
            || !request.velocity.is_finite()
            || request.sort_depth.is_some_and(|depth| !depth.is_finite())
        {
            continue;
        }
        let Some(preset) = presets.presets.get(&request.kind) else {
            warn!("No particle preset registered for {:?}", request.kind);
            continue;
        };
        let mut effect = ParticleEffect::new(preset.effect.clone());
        effect.prng_seed = Some(rand::random());
        let mut properties = EffectProperties::default();
        // Hanabi discards properties not declared by a custom preset, allowing
        // existing effects to use this API without opting into velocity input.
        properties.set(
            INITIAL_VELOCITY_PROPERTY,
            request.velocity.extend(0.0).into(),
        );
        commands.spawn((
            effect,
            properties,
            EffectMaterial {
                images: preset.images.clone(),
            },
            Transform::from_translation(
                request.position.extend(
                    request
                        .sort_depth
                        .unwrap_or_else(|| y_sort_z(request.position) - 0.02),
                ),
            ),
            ParticleBurst(Timer::new(preset.duration, TimerMode::Once)),
            Name::new(format!("Particles: {:?}", request.kind)),
        ));
        active += 1;
    }
}

fn cleanup_particle_effects(
    mut commands: Commands,
    time: Res<Time>,
    mut bursts: Query<(Entity, &mut ParticleBurst)>,
) {
    for (entity, mut burst) in &mut bursts {
        if burst.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

pub(crate) fn emit_movement_dust(
    mut requests: MessageWriter<SpawnParticles>,
    time: Res<Time>,
    world: Res<PhysicalWorld>,
    mut actors: Query<(
        &Transform,
        &MovementDustMotion,
        &mut MovementDustEmitter,
        Option<&PhysicalTranslation>,
        Option<&YSortOffset>,
    )>,
) {
    for (transform, motion, mut emitter, physical, sort_offset) in &mut actors {
        let feet = transform.translation.xy();
        let terrain_position = physical.map_or(feet, |position| position.0);
        if !motion.velocity.is_finite()
            || motion.velocity.length_squared() < 1.0
            || !world
                .get_tile(world_to_int_tile(terrain_position))
                .is_some_and(|tile| tile != TileType::Water)
        {
            emitter.cooldown = 0.0;
            continue;
        }
        let interval = if motion.running {
            emitter.run_interval
        } else {
            emitter.walk_interval
        }
        .max(0.001);
        emitter.cooldown = emitter.cooldown.min(interval) - time.delta_secs();
        if emitter.cooldown <= 0.0 {
            let position = feet
                + emitter.foot_offset
                + motion.velocity.normalize_or_zero() * emitter.direction_offset;
            let actor_depth = y_sort_z(y_sort_pivot(
                feet,
                sort_offset.map_or(0.0, |offset| offset.0),
            ));
            let depth = actor_depth + 0.02;
            requests.write(
                SpawnParticles::dust(position)
                    .with_velocity(motion.velocity * emitter.velocity_inheritance)
                    .with_sort_depth(depth),
            );
            // One burst per frame at most, even after a hitch or debug-speed travel.
            emitter.cooldown = if emitter.cooldown <= -interval {
                interval
            } else {
                emitter.cooldown + interval
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk};

    fn service_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ParticleEffects>()
            .init_resource::<water_vapor::WaterVaporEmitter>()
            .init_resource::<Assets<EffectAsset>>()
            .add_message::<SpawnParticles>()
            .add_systems(
                Update,
                (cleanup_particle_effects, spawn_particle_effects).chain(),
            );
        let effect = app
            .world_mut()
            .resource_mut::<Assets<EffectAsset>>()
            .add(dust_effect());
        app.world_mut().resource_mut::<ParticleEffects>().register(
            ParticleKind::Dust,
            ParticlePreset {
                effect,
                images: vec![Handle::default()],
                duration: Duration::from_secs(1),
            },
        );
        app
    }

    #[test]
    fn dust_definition_generates_shaders_with_variation_and_configured_opacity() {
        let effect = dust_effect();
        bevy_hanabi::EffectShaderSources::generate(&effect, None, 0)
            .expect("the actual dust expression graph must generate valid shaders");
        assert_eq!(effect.alpha_mode, bevy_hanabi::AlphaMode::Blend);
        assert_eq!(effect.texture_layout().layout.len(), 1);
        assert!(effect.particle_layout().contains(Attribute::SIZE));
        assert!(effect.particle_layout().contains(Attribute::F32_0));
        assert!(
            effect
                .properties()
                .iter()
                .any(|property| property.name() == INITIAL_VELOCITY_PROPERTY)
        );
        let colors = dust_color_gradient();
        assert_eq!(colors.sample(0.0).w, DUST_OPACITY);
        assert_eq!(colors.sample(1.0).w, 0.0);
        for i in 0..=20 {
            let opacity = colors.sample(i as f32 / 20.0).w;
            assert!(
                (-0.000001..=DUST_OPACITY + 0.000001).contains(&opacity),
                "opacity {opacity}"
            );
        }
    }

    #[test]
    fn messages_spawn_shared_effect_assets_and_automatically_clean_up() {
        let mut app = service_app();
        let position = Vec2::new(-20.0, 70.0);
        let velocity = Vec2::new(115.0, -40.0);
        app.world_mut()
            .write_message(SpawnParticles::dust(position).with_velocity(velocity));
        app.update();
        let mut query = app.world_mut().query::<(
            Entity,
            &ParticleEffect,
            &EffectMaterial,
            &Transform,
            &EffectProperties,
        )>();
        let (entity, effect, material, transform, properties) = query.single(app.world()).unwrap();
        assert_eq!(
            properties.get_stored(INITIAL_VELOCITY_PROPERTY),
            Some(velocity.extend(0.0).into())
        );
        assert_eq!(transform.translation.xy(), position);
        assert!(transform.translation.z < y_sort_z(position));
        assert_eq!(material.images.len(), 1);
        assert_eq!(
            effect.handle,
            app.world().resource::<ParticleEffects>().presets[&ParticleKind::Dust].effect
        );
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(2));
        app.update();
        assert!(app.world().get_entity(entity).is_err());
    }

    #[test]
    fn water_vapor_uses_its_own_preset_and_cleanup_duration() {
        let mut app = service_app();
        let effect = app
            .world_mut()
            .resource_mut::<Assets<EffectAsset>>()
            .add(water_vapor::effect());
        app.world_mut().resource_mut::<ParticleEffects>().register(
            ParticleKind::WaterVapor,
            ParticlePreset {
                effect: effect.clone(),
                images: vec![Handle::default()],
                duration: Duration::from_secs_f32(water_vapor::MAX_LIFETIME + 0.3),
            },
        );
        app.world_mut().write_message(
            SpawnParticles::water_vapor(Vec2::new(1.0, 40.0)).with_velocity(Vec2::new(0.0, 3.0)),
        );
        app.update();
        let mut query = app
            .world_mut()
            .query::<(Entity, &ParticleEffect, &EffectProperties)>();
        let (entity, instance, properties) = query.single(app.world()).unwrap();
        assert_eq!(instance.handle, effect);
        assert_eq!(
            properties.get_stored(INITIAL_VELOCITY_PROPERTY),
            Some(Vec3::new(0.0, 3.0, 0.0).into())
        );
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));
        app.update();
        assert!(app.world().get_entity(entity).is_ok());
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));
        app.update();
        assert!(app.world().get_entity(entity).is_err());
    }

    #[test]
    fn particle_messages_can_draw_in_front_of_and_behind_the_actor_plane() {
        let mut app = service_app();
        let feet = Vec2::new(20.0, 80.0);
        let actor_depth = y_sort_z(y_sort_pivot(feet, -0.5));
        for offset in [-0.02, 0.02] {
            app.world_mut()
                .write_message(SpawnParticles::dust(feet).with_sort_depth(actor_depth + offset));
        }
        app.update();
        let mut query = app
            .world_mut()
            .query_filtered::<&Transform, With<ParticleBurst>>();
        let mut depths: Vec<_> = query
            .iter(app.world())
            .map(|transform| transform.translation.z)
            .collect();
        depths.sort_by(f32::total_cmp);
        assert_eq!(depths, vec![actor_depth - 0.02, actor_depth + 0.02]);
    }

    #[test]
    fn custom_presets_share_the_spawn_api_and_burst_limit() {
        let mut app = service_app();
        let effect = app.world().resource::<ParticleEffects>().presets[&ParticleKind::Dust]
            .effect
            .clone();
        let custom = ParticleKind::Custom("test puff");
        app.world_mut().resource_mut::<ParticleEffects>().register(
            custom,
            ParticlePreset {
                effect,
                images: vec![Handle::default()],
                duration: Duration::from_secs(1),
            },
        );
        for _ in 0..MAX_ACTIVE_BURSTS + 5 {
            app.world_mut()
                .write_message(SpawnParticles::new(custom, Vec2::ZERO));
        }
        app.update();
        let mut query = app
            .world_mut()
            .query_filtered::<Entity, With<ParticleBurst>>();
        assert_eq!(query.iter(app.world()).count(), MAX_ACTIVE_BURSTS);
        app.world_mut()
            .write_message(SpawnParticles::dust(Vec2::ZERO));
        app.update();
        assert_eq!(query.iter(app.world()).count(), MAX_ACTIVE_BURSTS);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(2));
        app.update();
        assert_eq!(query.iter(app.world()).count(), 0);
    }

    fn dust_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<PhysicalWorld>()
            .add_message::<SpawnParticles>()
            .add_systems(Update, emit_movement_dust);
        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .insert_chunk(
                IVec2::ZERO,
                Chunk {
                    elevation: [[1; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Dirt; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                },
            );
        app
    }

    fn dust_step(app: &mut App, seconds: f32) -> Vec<SpawnParticles> {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(seconds));
        app.update();
        app.world_mut()
            .resource_mut::<Messages<SpawnParticles>>()
            .drain()
            .collect()
    }

    #[test]
    fn movement_dust_is_sparser_when_walking_and_skips_stationary_or_water() {
        let mut app = dust_app();
        let actor = app
            .world_mut()
            .spawn((
                Transform::from_xyz(8.0, 8.0, 0.0),
                MovementDustEmitter::default(),
                MovementDustMotion {
                    velocity: Vec2::X * 100.0,
                    running: true,
                },
                YSortOffset(-0.5),
            ))
            .id();
        let first = dust_step(&mut app, 0.0);
        assert_eq!(first.len(), 1);
        assert_eq!(
            first[0].position,
            Vec2::new(11.0, 5.0),
            "retain the existing default offset"
        );
        assert_eq!(first[0].velocity, Vec2::X * 100.0);
        let actor_depth = y_sort_z(y_sort_pivot(Vec2::splat(8.0), -0.5));
        assert!((first[0].sort_depth.unwrap() - actor_depth - 0.02).abs() < 0.0001);
        assert!(dust_step(&mut app, 0.04).is_empty());
        assert_eq!(
            dust_step(&mut app, DUST_RUN_INTERVAL - 0.04 + 0.001).len(),
            1
        );
        app.world_mut()
            .get_mut::<MovementDustMotion>(actor)
            .unwrap()
            .running = false;
        assert_eq!(dust_step(&mut app, DUST_WALK_INTERVAL * 2.0).len(), 1);
        assert!(
            dust_step(&mut app, 0.0).is_empty(),
            "hitches must not leave a backlog"
        );
        assert!(dust_step(&mut app, 0.1).is_empty());
        assert_eq!(
            dust_step(&mut app, DUST_WALK_INTERVAL - 0.1 + 0.001).len(),
            1
        );
        app.world_mut()
            .get_mut::<MovementDustMotion>(actor)
            .unwrap()
            .velocity = Vec2::ZERO;
        assert!(dust_step(&mut app, 0.5).is_empty());
        app.world_mut()
            .get_mut::<MovementDustMotion>(actor)
            .unwrap()
            .velocity = Vec2::X * 100.0;
        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .set_tile(IVec2::ZERO, TileType::Water);
        assert!(dust_step(&mut app, 0.5).is_empty());
        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .set_tile(IVec2::ZERO, TileType::Dirt);
        assert_eq!(dust_step(&mut app, 0.0).len(), 1);
    }

    #[test]
    fn generic_emitters_have_independent_cooldowns_without_player_components() {
        let mut app = dust_app();
        let runner = app
            .world_mut()
            .spawn((
                Transform::from_xyz(8.0, 8.0, 0.0),
                MovementDustEmitter::default(),
                MovementDustMotion {
                    velocity: Vec2::X * 64.0,
                    running: true,
                },
            ))
            .id();
        app.world_mut().spawn((
            Transform::from_xyz(40.0, 8.0, 0.0),
            MovementDustEmitter::default(),
            MovementDustMotion {
                velocity: Vec2::X * 24.0,
                running: false,
            },
        ));
        assert_eq!(dust_step(&mut app, 0.0).len(), 2);
        let requests = dust_step(&mut app, DUST_RUN_INTERVAL + 0.001);
        assert_eq!(requests.len(), 1);
        assert!(requests[0].position.x < 20.0);
        app.world_mut()
            .get_mut::<MovementDustMotion>(runner)
            .unwrap()
            .velocity = Vec2::ZERO;
        let requests = dust_step(&mut app, DUST_WALK_INTERVAL - DUST_RUN_INTERVAL);
        assert_eq!(requests.len(), 1);
        assert!(requests[0].position.x > 30.0);
    }

    #[test]
    fn dust_checks_physical_terrain_but_emits_at_rendered_feet() {
        let mut app = dust_app();
        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .set_tile(IVec2::new(1, 2), TileType::Water);
        app.world_mut().spawn((
            Transform::from_xyz(24.0, 30.0, 0.0),
            PhysicalTranslation(Vec2::new(24.0, 40.0)),
            MovementDustEmitter::default(),
            MovementDustMotion {
                velocity: Vec2::Y * 18.0,
                running: false,
            },
        ));
        assert!(dust_step(&mut app, 0.0).is_empty());
        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .set_tile(IVec2::new(1, 2), TileType::Dirt);
        let requests = dust_step(&mut app, 0.0);
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].position, Vec2::new(24.0, 30.0));
        assert_eq!(requests[0].velocity, Vec2::Y * 18.0);
    }
}
