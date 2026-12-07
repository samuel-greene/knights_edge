# Development

[Documentation home](../README.md)

## Build and run

The crate uses Rust edition 2024. Use a toolchain that supports that edition and the locked dependencies. There is no `rust-toolchain.toml` or declared `rust-version`, so the repository does not currently pin a toolchain or state a tested minimum Rust version.

Install the native compiler/linker and platform libraries needed by Bevy's enabled window, graphics, and audio backends. Run Cargo from the repository root, where `Cargo.toml`, `Cargo.lock`, and `assets/` live.

```sh
cargo run --locked
cargo run --release --locked
```

For short iteration cycles, use `cargo run --locked -- --debug-world`. The [tiny debug world](WORLD_GENERATION.md#tiny-debug-world) guarantees every biome, a river, a lake, and ocean in 128 × 128 tiles. Normal generation remains the default when the flag is omitted.

### Faster compilation during development

Use the development aliases to dynamically link Bevy, so edits to game code do not require statically linking the entire engine again:

```sh
cargo dev -- --debug-world
cargo dev-build
```

These enable the `dev` feature (`bevy/dynamic_linking`). The first build compiles the shared engine library and can take longer; subsequent game-code builds reuse it. Keep using the same feature set while iterating to reuse Cargo's build cache. For a compiler timing report, run `cargo dev-build --timings` and open `target/cargo-timings/cargo-timing.html`.

For type checking without building an executable, use `cargo check --locked --features dev`. Add `--offline` to any of these commands once dependencies are cached.

Use `cargo build --release --locked` for distribution, without the `dev` feature. Dynamically linked development executables require the Bevy shared library; launch them through Cargo, which configures the library search path.

`Cargo.lock` records dependency revisions, including the lighting plugin fetched from its `bevy-0.19` Git branch. `--locked` prevents Cargo from silently changing that resolution. Avoid updating the engine and its rendering plugins independently without checking their compatibility.

The manifest currently uses Bevy 0.19.1, `bevy_ecs_tilemap` 0.19.0, `bevy_spritesheet_animation` 7.0.1, FastNoise Lite 1.1.1, and `bevy-inspector-egui` 0.37.0. The inspector's Egui plugin is installed, but `WorldInspectorPlugin` is commented out in `main.rs`.

Once registry and Git dependencies are cached, add `--offline` to work without network access:

```sh
cargo run --locked --offline
```

## Validation

Run the focused suite while iterating:

```sh
cargo test --locked -- --skip complete_archipelago_has_mainlands_nearby_islets_and_local_rivers
```

Useful narrower filters include:

```sh
cargo test --locked world_generation::flow
cargo test --locked wider_tributaries
cargo test --locked carved_river_flow_turns
cargo test --locked chunk_requests_cover_zoomed_out
cargo test --locked water_shader_passes_wgsl_composition_and_validation
```

Run the complete suite for changes that affect full-world topology, generation constraints, or the integration between terrain and rivers:

```sh
cargo test --locked
```

For generation metrics and diagnostic output:

```sh
cargo test --locked complete_archipelago_has_mainlands_nearby_islets_and_local_rivers -- --nocapture
```

The full-world test processes all 16.8 million tiles and can take several minutes in a debug build. The focused suite omits that one test. Shader tests validate WGSL composition and uniform layout, but do not replace an in-game visual check.

Other useful checks:

```sh
cargo check --locked
git diff --check
```

Some existing files do not match rustfmt's current output. To check only edited files without recursively formatting their child modules:

```sh
rustfmt --edition 2024 --check --config skip_children=true src/world_generation/systems.rs
```

For camera or rendering changes, exercise held zoom keys, camera follow, `F4`, and chunk edges in game. For water changes, inspect one-tile channels, bends, lake outlets, shores, and chunk boundaries. For world-generation tuning, restart and use the diagnostic map and height outlines.

## Asset workflow

| Directory | Runtime content |
| --- | --- |
| `assets/animations/` | Player and other sprite sheets |
| `assets/textures/` | Foliage variants, berry stages, items, torches, shadows, and effects |
| `assets/tilesets/` | Terrain atlases, overlays, and masks |
| `assets/shaders/` | WGSL terrain/water, grass sway, rain, and reflection shaders |
| `assets/sounds/` | Music, ambience, footsteps, and interaction audio |
| `assets/particles/` | Exported gameplay particle textures, including running dust |

Aseprite source files accompany many PNG exports. The runtime loads the exported images; editing an `.aseprite` file alone does not update its PNG.

Bevy asset paths are relative to `assets/`, such as `textures/dense_grass/dense_grass.png`. `load_random_from_asset_dir` selects a matching exported file from a texture or sound directory and strips the `assets/` prefix before returning it. A directory can therefore hold multiple foliage variants.

Asset watching is requested in `main.rs`. Rust constants, spawn rules, and world-generation settings still require recompilation and a new session. Keep the `assets/` directory available when running or distributing a locally built binary; the current project does not embed its assets into the executable.

### Sound cues

Press `F2` to show sound names in-game. World sounds appear at their source, and music and global ambience appear in a list at the bottom of the screen. A one-shot label lasts about half a second. A loop stays labeled while its source is active. Red text marks a missing cue WAV, including cues that are playing a fallback clip.

To add or replace a clip, save it as `assets/sounds/<cue_name>.wav` and relaunch the game. For example, `assets/sounds/player_footstep.wav` takes over from `grass_running.wav` and plays once per step. `player_attack.wav`, `item_consume.wav`, and `torch_place.wav` take over from the shared `item_pickup.wav` clip. New files require no code change for a cue that already appears in the overlay.

| Ambient cue | Trigger |
| --- | --- |
| `deer_eat` | A deer starts foraging at a ripe berry bush |
| `deer_startle` | A deer starts fleeing a predator |
| `bear_roar` | A bear starts hunting |
| `grass_rustle` | The player steps through tall, dense, or dead grass |
| `tree_rustle` | A sword strike shakes a tree |
| `bird_chirp` / `owl_hoot` | Occasional calls from nearby trees during the day / night |
| `wind_gust` | A wind gust passes near the player |

To add a cue to another action, write a `PlaySound` message with its name, location, and volume. Use `PlaySound::spatial` for playback that pans and attenuates from a world position, or `SoundLocation::Global` for a bottom-list entry.

## Where to make common changes

| Change | Source |
| --- | --- |
| Controls or movement speed | `player/player_movement_physics.rs`; water speed adjustment in `player.rs` |
| Zoom speed or limits | `player/player_camera.rs` |
| Visible terrain coverage | `camera_chunk_bounds` in `world_rendering/systems.rs` |
| World size, height range, or chunk size | `world_generation.rs` |
| Seed or noise fields | `noise.rs` |
| Island outline, straits, or inlet noise | `world_generation/archipelago.rs` |
| Biome rules, river routing, or shrub density | `world_generation/systems.rs` |
| Slope constraint | `world_generation/elevation.rs` |
| Corner-flow calculation and shoreline projection | `world_generation/flow.rs` |
| Water opacity, speed, foam, or surface detail | `WaterSurfaceSettings` in `world_rendering.rs` and `assets/shaders/tile_map_overlay.wgsl` |
| Foliage appearance and sway | `spawn_foliage` in `world_rendering/systems.rs` and `assets/shaders/grass_sway.wgsl` |
| Hanabi presets, effect spawning, or running dust | `graphics/particle_effects.rs`; see the [particle guide](PARTICLES.md) |
| Item stacks and abilities | `inventory.rs` |
| Berry growth, harvesting, or torch behavior | `tile_entities.rs` |
| Day duration or lighting curve | `daycycle.rs` |

Paths in this table are relative to `src/` unless they start with `assets/`. The [architecture guide](ARCHITECTURE.md) explains the module boundaries and edit-message flow.

## Troubleshooting and current limits

| Symptom | Check |
| --- | --- |
| Missing textures or audio | Run from the repository root; verify exported files and asset-relative paths |
| Initial build cannot resolve dependencies | Allow the first fetch of registry and Git dependencies; use offline mode only after caching them |
| Startup appears slow | Check generation progress with `F3`, then `1`; a full physical world is prepared before exploration |
| New generation settings are not visible | Rebuild and restart; there is no live regeneration command |
| Number keys no longer change inventory | Leave `F3` developer mode with `F1`, or use the mouse wheel |
| Berry seeds cannot be planted | Check the facing tile's surface and occupancy; planting needs suitable grass or dirt |
| A defined item or creature is absent | Check its spawn path and plugin registration; only the sword starts in inventory, and fireflies are disabled |
| A physical tile edit is not reflected visually | Use the world-control edit messages so dirty tile/foliage updates reach the renderer |

There is no save/load implementation, crafting system, terrain collision/cliff wall system, or enabled creature population. Item damage and placement helpers exist, but a complete combat and survival progression loop is still under development.
