//! Water mist uses the same one-shot preset/message path as movement dust.
use bevy::prelude::*;
use bevy_hanabi::{Gradient, prelude::*};

use super::{INITIAL_VELOCITY_PROPERTY, MAX_ACTIVE_BURSTS, ParticleBurst, SpawnParticles};
use crate::{
    noise::white_noise_2d,
    player::player_camera::PlayerCamera,
    world_control::world_to_int_tile,
    world_generation::{CHUNK_SIZE, PhysicalWorld, WORLD_SIZE_TILES},
    world_rendering::{TILE_SIZE, TileRenderingMode, systems::y_sort_z},
};

pub(super) const TEXTURE: &str = "particles/water_vapor.png";
pub(super) const MAX_LIFETIME: f32 = 1.6;
const OPACITY: f32 = 0.22;
const EMISSION_INTERVAL: f32 = 0.1;
const BURSTS_PER_INTERVAL: usize = 5;
const WATER_TILES_PER_SOURCE: f32 = 20.0;
const FLOW_DRIFT_SPEED: f32 = 6.0;

fn colors() -> Gradient<Vec4> {
    let mut colors = Gradient::new();
    colors.add_key(0.0, Vec4::new(1.0, 1.0, 1.0, 0.0));
    colors.add_key(0.15, Vec4::new(1.0, 1.0, 1.0, OPACITY));
    colors.add_key(0.6, Vec4::new(1.0, 1.0, 1.0, OPACITY * 0.6));
    colors.add_key(1.0, Vec4::new(1.0, 1.0, 1.0, 0.0));
    colors
}

pub(super) fn effect() -> EffectAsset {
    let writer = ExprWriter::new();
    let init_age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0).expr());
    let lifetime =
        writer.rand(ScalarType::Float) * writer.lit(0.5) + writer.lit(MAX_LIFETIME - 0.5);
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, lifetime.expr());
    let init_position = SetPositionCircleModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        axis: writer.lit(Vec3::Z).expr(),
        radius: writer.lit(1.0).expr(),
        dimension: ShapeDimension::Volume,
    };
    let inherited = writer.add_property(INITIAL_VELOCITY_PROPERTY, Vec3::ZERO.into());
    let rise =
        writer.lit(Vec3::Y) * (writer.rand(ScalarType::Float) * writer.lit(3.0) + writer.lit(4.0));
    let init_velocity =
        SetAttributeModifier::new(Attribute::VELOCITY, (writer.prop(inherited) + rise).expr());
    // Multiplying independent uniform samples strongly favors tiny puffs,
    // while still allowing occasional sizes near the (smaller) upper limit.
    let size = writer.rand(ScalarType::Float)
        * writer.rand(ScalarType::Float)
        * writer.rand(ScalarType::Float)
        * writer.lit(13.0)
        + writer.lit(2.0);
    let init_size = SetAttributeModifier::new(Attribute::SIZE, size.expr());
    let grow = SetAttributeModifier::new(
        Attribute::SIZE,
        (writer.attr(Attribute::SIZE) * (writer.lit(1.0) + writer.delta_time() * writer.lit(0.35)))
            .expr(),
    );
    let init_angle = SetAttributeModifier::new(
        Attribute::F32_0,
        (writer.rand(ScalarType::Float) * writer.lit(0.5) - writer.lit(0.25)).expr(),
    );
    let rotation = writer.attr(Attribute::F32_0).expr();
    let drag = LinearDragModifier::new(writer.lit(0.6).expr());
    let texture_slot = writer.lit(0u32).expr();
    let mut module = writer.finish();
    module.add_texture_slot("water_vapor");

    EffectAsset::new(4, SpawnerSettings::once(2.0.into()), module)
        .with_name("Water vapor")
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
        .update(grow)
        .render(ColorOverLifetimeModifier::new(colors()))
        .render(OrientModifier::new(OrientMode::ParallelCameraDepthPlane).with_rotation(rotation))
        .render(ParticleTextureModifier {
            texture_slot,
            sample_mapping: ImageSampleMapping::Modulate,
        })
}

#[derive(Clone, Copy, Debug)]
struct VaporPoint {
    position: Vec2,
    velocity: Vec2,
}

#[derive(Resource, Default)]
pub(super) struct WaterVaporEmitter {
    cooldown: f32,
    bounds: Option<(IVec2, IVec2)>,
    revision: u64,
    points: Vec<VaporPoint>,
    cursor: usize,
}

// Cache a chunk-aligned region around the view so following the player does
// not rescan water every frame. Never scan the entire 4096² world.
fn visible_bounds(
    transform: &Transform,
    projection: &Projection,
    mode: TileRenderingMode,
) -> Option<(IVec2, IVec2)> {
    let Projection::Orthographic(projection) = projection else {
        return None;
    };
    let scale = Vec2::new(1.0, mode.vertical_scale());
    let chunk = IVec2::splat(CHUNK_SIZE as i32);
    let min = world_to_int_tile((transform.translation.xy() + projection.area.min) / scale)
        .div_euclid(chunk)
        * chunk;
    let max = (world_to_int_tile((transform.translation.xy() + projection.area.max) / scale)
        .div_euclid(chunk)
        + IVec2::ONE)
        * chunk
        - IVec2::ONE;
    Some((
        min.max(IVec2::splat(-WORLD_SIZE_TILES / 2)),
        max.min(IVec2::splat(WORLD_SIZE_TILES / 2 - 1)),
    ))
}

fn vapor_points(world: &PhysicalWorld, min: IVec2, max: IVec2) -> Vec<VaporPoint> {
    let mut candidates = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let tile = IVec2::new(x, y);
            // Coordinate noise keeps roughly 1/20 of water tiles selected,
            // independent of the camera, frame rate, and current speed.
            if white_noise_2d(x, y) >= 1.0 / WATER_TILES_PER_SOURCE {
                continue;
            }
            let Some(flow) = world.get_water_flow(tile) else {
                continue;
            };
            candidates.push(VaporPoint {
                position: (tile.as_vec2() + Vec2::splat(0.5)) * TILE_SIZE,
                velocity: (flow[0][0] + flow[0][1] + flow[1][0] + flow[1][1]) * 0.25,
            });
        }
    }
    candidates
}

pub(super) fn emit_water_vapor(
    mut requests: MessageWriter<SpawnParticles>,
    time: Res<Time>,
    world: Res<PhysicalWorld>,
    mode: Res<TileRenderingMode>,
    camera: Query<(&Transform, &Projection), With<PlayerCamera>>,
    bursts: Query<(), With<ParticleBurst>>,
    mut emitter: ResMut<WaterVaporEmitter>,
) {
    emitter.cooldown -= time.delta_secs();
    if emitter.cooldown > 0.0 {
        return;
    }
    // No catch-up queue after hitches or while world generation is paused.
    emitter.cooldown = EMISSION_INTERVAL;
    let bounds = camera
        .single()
        .ok()
        .and_then(|(transform, projection)| visible_bounds(transform, projection, *mode));
    let Some((min, max)) = bounds else {
        emitter.bounds = None;
        emitter.points.clear();
        return;
    };
    if emitter.bounds != bounds || emitter.revision != world.water_flow_revision() {
        emitter.points = vapor_points(&world, min, max);
        emitter.bounds = bounds;
        emitter.revision = world.water_flow_revision();
    }
    let count = emitter.points.len();
    // Leave room for the movement-dust request queued earlier in this chain.
    // Only advance past sites whose requests fit into the shared burst pool.
    let available = MAX_ACTIVE_BURSTS
        .saturating_sub(bursts.iter().count())
        .saturating_sub(1);
    let scale = Vec2::new(1.0, mode.vertical_scale());
    for _ in 0..count.min(BURSTS_PER_INTERVAL).min(available) {
        let point = emitter.points[emitter.cursor % count];
        emitter.cursor = emitter.cursor.wrapping_add(1);
        let jitter =
            Vec2::new(rand::random::<f32>() - 0.5, rand::random::<f32>() - 0.5) * TILE_SIZE;
        let position = (point.position + jitter) * scale;
        requests.write(
            SpawnParticles::water_vapor(position)
                .with_velocity(point.velocity * FLOW_DRIFT_SPEED * scale)
                .with_sort_depth(y_sort_z(position) + 0.02),
        );
    }
}

// Keep audio attached to persistent water sites, not the short-lived mist bursts.
#[derive(Component)]
pub(super) struct CreekSource(Vec2);

const CREEK_RADIUS: f32 = TILE_SIZE * 10.0;
const CREEK_VOLUME: f32 = 0.16;

fn creek_gain(distance: f32) -> f32 {
    (1.0 - distance / CREEK_RADIUS).clamp(0.0, 1.0).powi(2)
}

pub(super) fn sync_creek_audio(
    mut commands: Commands,
    emitter: Res<WaterVaporEmitter>,
    mode: Res<TileRenderingMode>,
    listener: Query<&Transform, With<SpatialListener>>,
    mut sources: Query<(
        Entity,
        &CreekSource,
        Option<&mut AudioSink>,
        &mut PlaybackSettings,
    )>,
    asset_server: Res<AssetServer>,
    mut sound: Local<Option<Handle<AudioSource>>>,
) {
    let listener = listener.single().ok().map(|t| t.translation.xy());
    let scale = Vec2::new(1.0, mode.vertical_scale());
    let active: Vec<_> = emitter
        .points
        .iter()
        .filter_map(|point| {
            let distance = ((point.position * scale - listener?) / scale).length();
            let gain = creek_gain(distance);
            (gain > 0.0).then_some((point.position, gain))
        })
        .collect();
    // Independent noise sources add in power; normalize dense river sections.
    let normalization = active
        .iter()
        .map(|(_, gain)| gain * gain)
        .sum::<f32>()
        .sqrt()
        .max(1.0);
    let mut existing = Vec::new();
    for (entity, source, sink, mut settings) in &mut sources {
        let Some((_, gain)) = active.iter().find(|(position, _)| *position == source.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        existing.push(source.0);
        let volume = bevy::audio::Volume::Linear(CREEK_VOLUME * gain / normalization);
        settings.volume = volume;
        if let Some(mut sink) = sink {
            sink.set_volume(volume);
        }
    }
    for (position, gain) in active {
        if existing.contains(&position) {
            continue;
        }
        let sound = sound.get_or_insert_with(|| asset_server.load("sounds/creek_noise.wav"));
        commands.spawn((
            Name::new("Water emitter creek sound"),
            CreekSource(position),
            AudioPlayer::new(sound.clone()),
            PlaybackSettings::LOOP.with_volume(bevy::audio::Volume::Linear(
                CREEK_VOLUME * gain / normalization,
            )),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk, TileType};
    use std::time::Duration;

    fn water_world() -> PhysicalWorld {
        let mut world = PhysicalWorld::default();
        for cy in -2..=1 {
            for cx in -2..=1 {
                world.insert_chunk(
                    IVec2::new(cx, cy),
                    Chunk {
                        elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    },
                );
            }
        }
        world
    }

    fn emitter_app(mode: TileRenderingMode) -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<WaterVaporEmitter>()
            .insert_resource(water_world())
            .insert_resource(mode)
            .add_message::<SpawnParticles>()
            .add_systems(Update, emit_water_vapor);
        let mut projection = OrthographicProjection::default_2d();
        let height = 256.0 * mode.vertical_scale();
        projection.area = Rect::new(-256.0, -height, 256.0, height);
        app.world_mut().spawn((
            PlayerCamera { decay_rate: 1.0 },
            Transform::default(),
            Projection::Orthographic(projection),
        ));
        app
    }

    fn step(app: &mut App, seconds: f32) -> Vec<SpawnParticles> {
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
    fn vapor_template_generates_shaders_and_fades_in_and_out() {
        let effect = effect();
        bevy_hanabi::EffectShaderSources::generate(&effect, None, 0)
            .expect("vapor's expression graph must generate shaders");
        assert_eq!(effect.alpha_mode, bevy_hanabi::AlphaMode::Blend);
        assert_eq!(effect.texture_layout().layout.len(), 1);
        assert!(effect.particle_layout().contains(Attribute::SIZE));
        assert!(effect.particle_layout().contains(Attribute::F32_0));
        assert!(
            effect
                .properties()
                .iter()
                .any(|p| p.name() == INITIAL_VELOCITY_PROPERTY)
        );
        assert_eq!(colors().sample(0.0).w, 0.0);
        assert_eq!(colors().sample(0.15).w, OPACITY);
        assert_eq!(colors().sample(1.0).w, 0.0);
    }

    #[test]
    fn sparse_water_sources_stay_selected_across_views_without_fast_flow_or_banks() {
        let mut world = water_world();
        let wide = vapor_points(&world, IVec2::splat(-16), IVec2::splat(15));
        let fraction = wide.len() as f32 / 1024.0;
        assert!(
            (0.03..0.07).contains(&fraction),
            "roughly 5% selected, got {fraction}"
        );
        let close = vapor_points(&world, IVec2::ZERO, IVec2::splat(7));
        assert!(!close.is_empty());
        let shared: Vec<_> = wide
            .iter()
            .filter(|point| {
                let tile = world_to_int_tile(point.position);
                tile.cmpge(IVec2::ZERO).all() && tile.cmple(IVec2::splat(7)).all()
            })
            .map(|point| point.position)
            .collect();
        assert_eq!(
            shared,
            close.iter().map(|point| point.position).collect::<Vec<_>>()
        );
        let tile = world_to_int_tile(close[0].position);
        world.set_tile(tile, TileType::Dirt);
        let updated = vapor_points(&world, IVec2::ZERO, IVec2::splat(32));
        assert!(
            updated
                .iter()
                .all(|point| world_to_int_tile(point.position) != tile)
        );
        assert!(
            updated
                .iter()
                .all(|point| world.get_tile(world_to_int_tile(point.position))
                    == Some(TileType::Water)),
            "land and unloaded tiles must never become vapor sources"
        );
    }

    #[test]
    fn emitter_waits_for_capacity_without_skipping_water_sources() {
        let mut app = emitter_app(TileRenderingMode::Standard);
        let points = vapor_points(
            app.world().resource::<PhysicalWorld>(),
            IVec2::splat(-16),
            IVec2::splat(15),
        );
        let mut active = Vec::new();
        for _ in 0..MAX_ACTIVE_BURSTS - 2 {
            active.push(
                app.world_mut()
                    .spawn(ParticleBurst(Timer::from_seconds(2.0, TimerMode::Once)))
                    .id(),
            );
        }
        let first = step(&mut app, EMISSION_INTERVAL);
        assert_eq!(
            first.len(),
            1,
            "leave a slot for this frame's movement dust"
        );
        assert_eq!(
            world_to_int_tile(first[0].position),
            world_to_int_tile(points[0].position)
        );
        active.push(
            app.world_mut()
                .spawn(ParticleBurst(Timer::from_seconds(2.0, TimerMode::Once)))
                .id(),
        );
        assert!(step(&mut app, EMISSION_INTERVAL).is_empty());
        for entity in active {
            app.world_mut().despawn(entity);
        }
        let resumed = step(&mut app, EMISSION_INTERVAL);
        assert_eq!(resumed.len(), BURSTS_PER_INTERVAL);
        assert_eq!(
            world_to_int_tile(resumed[0].position),
            world_to_int_tile(points[1].position),
            "resume at the next source instead of advancing past dropped requests"
        );
    }

    #[test]
    fn emitter_limits_bursts_projects_with_terrain_and_invalidates_after_edits() {
        let mut app = emitter_app(TileRenderingMode::Perspective);
        let points = vapor_points(
            app.world().resource::<PhysicalWorld>(),
            IVec2::splat(-16),
            IVec2::splat(15),
        );
        let first = step(&mut app, 0.0);
        assert_eq!(first.len(), BURSTS_PER_INTERVAL);
        let scale = Vec2::new(1.0, TileRenderingMode::Perspective.vertical_scale());
        for (request, point) in first.iter().zip(&points) {
            assert_eq!(request.kind, super::super::ParticleKind::WaterVapor);
            assert_eq!(
                world_to_int_tile(request.position / scale),
                world_to_int_tile(point.position)
            );
            assert_eq!(request.velocity, point.velocity * FLOW_DRIFT_SPEED * scale);
            assert_eq!(request.sort_depth, Some(y_sort_z(request.position) + 0.02));
        }
        assert!(step(&mut app, EMISSION_INTERVAL * 0.4).is_empty());
        assert_eq!(
            step(&mut app, 2.0).len(),
            BURSTS_PER_INTERVAL,
            "no hitch backlog"
        );
        {
            let mut world = app.world_mut().resource_mut::<PhysicalWorld>();
            for point in points {
                world.set_tile(world_to_int_tile(point.position), TileType::Dirt);
            }
        }
        assert!(
            step(&mut app, EMISSION_INTERVAL).is_empty(),
            "edited sources must be removed from the cache"
        );
    }
}
