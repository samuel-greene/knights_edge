# Particle effects

[Documentation home](../README.md)

The reusable burst system lives in [particle_effects.rs](../src/graphics/particle_effects.rs). `GraphicsPlugin` installs `ParticleEffectsPlugin`, which installs Hanabi, loads shared presets once, handles spawn requests, and removes expired effect instances. Hanabi 0.19 is enabled with its `2d` feature to match the game's Bevy 0.19 renderer.

## Spawn particles from a system

Add a `MessageWriter<SpawnParticles>` to the system that owns the gameplay event:

```rust
use bevy::prelude::*;
use crate::graphics::particle_effects::SpawnParticles;

fn example_effect(mut particles: MessageWriter<SpawnParticles>) {
    particles.write(SpawnParticles::dust(Vec2::new(100.0, 50.0)));
}
```

Positions are world coordinates, not screen coordinates or tile indices. Pass an actor's `Transform::translation.xy()` or use `tile_to_world` for a tile center. The spawn handler defaults to a depth just behind the sorting plane at that position. Gameplay systems do not need asset handles, particle components, or cleanup timers.

Optional builders pass the source's world velocity and an explicit sorting depth:

```rust
particles.write(
    SpawnParticles::dust(position)
        .with_velocity(player_velocity)
        .with_sort_depth(actor_depth + 0.02),
);
```

Here `position` and `player_velocity` are `Vec2` values, with velocity in world units per second. `actor_depth` is the actor's sorting Z; a larger value draws in front and a smaller one draws behind. The movement emitter calculates the actor's current sorting plane, including `YSortOffset`, and places each burst 0.02 above that plane. All puffs in a burst share that sorting depth.

`SpawnParticles::new(kind, position)` uses the same path for every registered effect. Messages are processed during `Update`; effects requested later in the schedule can be processed the following frame.

## Walking and running dust

The dust preset uses `assets/particles/dust_particle.png`. Each burst emits three
particles with randomized 0.4–0.6-second lifetimes and fading opacity.

Movement dust is opt-in per actor through `MovementDustEmitter`. It automatically
adds `MovementDustMotion`; the actor's movement system supplies render-world
velocity and a running flag. Zero velocity stops emission. The player and shared
creature navigation both supply this input, and deer enable it in their species
definition. No player or species marker is required by the emitter.

Each emitter owns its cooldown. Defaults emit every 0.27 seconds while running
and 0.56 seconds while walking, with at most one burst per actor per frame and no
catch-up backlog after a hitch. Standing still, unloaded terrain, and water do
not emit dust. Terrain lookup uses `PhysicalTranslation` when present, while
bursts spawn at rendered feet, so perspective terrain uses the correct surface.

The emitter exposes `walk_interval`, `run_interval`, `foot_offset`,
`direction_offset`, and `velocity_inheritance`. By default puffs inherit the
actor's render-world velocity and use the existing offset (3 units forward and
3 units down). `DUST_DRAG = 5` slows particles after emission.

To enable dust for another creature, set this in its appearance definition:

```rust
movement_dust: Some(MovementDustEmitter::default()),
```

Import `MovementDustEmitter` from `crate::graphics::particle_effects`. Shared
creature navigation handles the motion input automatically. Other kinds of actor
can attach an emitter alongside a Transform and update `MovementDustMotion`
themselves; they need no creature AI or player controls.

Dust uses alpha blending and GPU simulation. Its texture and effect definition are shared between instances. The dust instance is removed after 0.9 seconds, allowing time for its particles to finish. The service caps the total number of active burst instances at 64 and drops excess requests rather than accumulating a queue.

## Water vapor

The `WaterVapor` preset uses `assets/particles/water_vapor.png` through the same shared Hanabi templates and spawn messages as dust. Each burst creates two white puffs with randomized size, slight rotation, and a 1.1–1.6-second lifetime. Starting sizes range from 2–15 world units, strongly weighted toward small puffs by multiplying three uniform random samples. Growth is proportional to current size, preserving the variation as puffs expand. Puffs rise gently and drift with the sampled current, fading in to 22% opacity and then fading out. Instances are cleaned up after 1.9 seconds.

The automatic emitter selects roughly one in every 20 loaded water tiles with a routed current, including flowing river channels and lake outlets. The tile-centered current must also be strong enough to move the burst. Selection uses deterministic coordinate noise, so the same tile remains selected when the camera moves or zooms. Bursts jitter within the selected tile and drift with the sampled current.

At most five bursts are requested every 0.1 seconds, cycling through selected points. The emitter caches points until the camera moves into another chunk region or the water-flow revision changes; it does not scan the whole world. Positions and flow velocities follow the terrain's F4 vertical projection. Vapor shares the service's overall 64-instance cap, leaving a slot for queued movement dust. When capacity is unavailable, it waits without skipping sources.

Other systems can request the same preset directly:

```rust
particles.write(SpawnParticles::water_vapor(position).with_velocity(flow_velocity));
```

The effect and automatic emission settings live in [water_vapor.rs](../src/graphics/particle_effects/water_vapor.rs). `WATER_TILES_PER_SOURCE`, `EMISSION_INTERVAL`, and `BURSTS_PER_INTERVAL` control where and how often clouds appear; `OPACITY`, `MAX_LIFETIME`, and `FLOW_DRIFT_SPEED` control their appearance and motion.

## Register another particle type

Build a Hanabi `EffectAsset` during startup, add it to `Assets<EffectAsset>`, and register its handle and textures with `ParticleEffects`. Custom names allow other modules to add effects without changing the spawn handler:

```rust
use std::time::Duration;
use crate::graphics::particle_effects::{
    ParticleEffects, ParticleKind, ParticlePreset, SpawnParticles,
};

// Inside your startup system, after building an effect and loading its texture:
presets.register(
    ParticleKind::Custom("sparks"),
    ParticlePreset {
        effect: spark_effect_handle,
        images: vec![spark_texture_handle],
        duration: Duration::from_secs_f32(0.8),
    },
);

// Inside the gameplay system that requests this effect:
particles.write(SpawnParticles::new(
    ParticleKind::Custom("sparks"),
    impact_position,
));
```

Here `presets` is `ResMut<ParticleEffects>` and `particles` is `MessageWriter<SpawnParticles>`. The handles come from your startup system; `impact_position` is a `Vec2`. Register before emitting requests. An unregistered kind is skipped with a warning.

Presets are for finite bursts. Configure a one-shot Hanabi spawner and finite particle lifetimes, then set `duration` long enough for the emission window, the longest particle lifetime, and initial setup. Order `images` to match the texture slots declared by the effect's module. Reuse the registered handle rather than building an `EffectAsset` for each request.

To receive `.with_velocity(...)` in a custom effect, declare a Vec3 property named `initial_velocity` (also exported as `INITIAL_VELOCITY_PROPERTY`) and use it to initialize `Attribute::VELOCITY`. The service supplies XY velocity with Z set to zero. Hanabi ignores this input for presets that do not declare that property.

The burst handler does not attach effects to moving entities. Particles simulate independently after spawning, using their captured velocity and the effect's update modifiers as the actor moves away. Continuous emitters or effects requiring custom attachment behavior can use Hanabi directly or extend the service.

## Tuning and checks

`DUST_OPACITY`, `DUST_MAX_LIFETIME`, `DUST_RUN_INTERVAL`, `DUST_WALK_INTERVAL`, and `DUST_DRAG` control opacity, lifetime, gait-specific emission cadence, and braking. `dust_effect` defines count, texture slot, rotation, and size variation. `setup_particle_effects` binds the supplied texture and cleanup duration. Keep cleanup longer than the maximum particle lifetime when changing either.

```sh
cargo test --locked --offline particle_effects -- --nocapture
```

The tests exercise shader-source generation, randomized attribute layouts, the configured opacity gradient, inherited velocity properties, front/back depth overrides, cleanup, custom presets and instance limits, and running/walking/water emission conditions. A visual check still requires a GPU-backed game run; Hanabi uses compute shaders.

The older camera-local leaves, wind lines, and rain splashes in [particles.rs](../src/graphics/particles.rs) remain sprite-based. New gameplay burst effects can use the Hanabi service independently of those environmental effects.
