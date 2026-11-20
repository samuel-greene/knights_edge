# Architecture

[Documentation home](../README.md)

## Entry point and modules

The game is one Rust binary. [main.rs](../src/main.rs) installs Bevy's default plugins, sprite-sheet animation, Egui, 2D lighting, and the game plugins. Textures use nearest-neighbor sampling, asset change watching is requested, and the window uses FIFO presentation.

| Source | Responsibility |
| --- | --- |
| [world_generation.rs](../src/world_generation.rs) and [world_generation/](../src/world_generation/) | Physical terrain, biome and foliage data, generation progress, river routes, and corner flow |
| [world_rendering.rs](../src/world_rendering.rs) and [world_rendering/](../src/world_rendering/) | Visible terrain entities, dual-grid tile selection, foliage materials, and water textures |
| [world_control.rs](../src/world_control.rs) | Tile/foliage edit messages and coordinate conversions |
| [player.rs](../src/player.rs) and [player/](../src/player/) | Player setup, movement input, camera, item dial, health display, and held-item UI |
| [physics.rs](../src/physics.rs) | Fixed-step position integration, damping, and render interpolation |
| [inventory.rs](../src/inventory.rs) | Item definitions, stacks, abilities, pickups, placement, and action notifications |
| [tile_entities.rs](../src/tile_entities.rs) | Torches, interaction dispatch, and nearby tile-entity simulation |
| [foliage.rs](../src/foliage.rs) | Berry growth and harvesting for berry bush foliage |
| [graphics.rs](../src/graphics.rs) and [graphics/](../src/graphics/) | Animation, lighting presentation, shadows, weather, particles, sway, reflection, and tree shaking |
| [graphics/particle_effects.rs](../src/graphics/particle_effects.rs) | Shared Hanabi burst presets, spawn messages, running dust, and effect cleanup |
| [noise.rs](../src/noise.rs) | Fixed seed, terrain-detail fields, and coordinate-based white noise |
| [daycycle.rs](../src/daycycle.rs) | Session day count and ambient lighting changes |
| [minimap.rs](../src/minimap.rs) | Active minimap image and terrain/depth coloring |
| [debug.rs](../src/debug.rs) | Diagnostics, generation map, depth visualization, and height outlines |
| [assets.rs](../src/assets.rs) | Select exported assets from a directory or resolve a fallback path |
| [creatures.rs](../src/creatures.rs) | Creature plugin entry point; firefly scheduling is currently disabled |

File presence does not imply runtime activation. For example, `player/attack.rs`, `player/equipment.rs`, and `common.rs` are not declared by the active module tree. The active minimap plugin comes from `src/minimap.rs`.

## Physical data and rendered entities

`PhysicalWorld` is the terrain source of truth. Its chunk map stores four 8 × 8 arrays: integer elevation, tile surface, optional foliage, and biome. It also stores river flow seeds, saved channel nodes and tile ownership, cached corner vectors, and a flow revision.

Tile type, biome, and foliage are separate concepts. A forest can contain grass, lush grass, dirt, and stone surfaces. River and Ocean are distinct biomes, even though both use the Water tile type. River-connected lake basins use the River biome.

`RenderWorld` holds terrain tilemap and foliage entities for the visible region. Loading and cleanup use the camera's orthographic area, a chunk of padding, and the terrain projection mode. Zooming out requests additional chunks; it does not generate new physical terrain.

`GeneratedChunkEntities` tracks procedural torches, which persist for the session and activate within a 7 × 7 chunk square around the player. Berry bushes stream with the other foliage. Their planting and regrowth dates live in `PhysicalWorld` by tile, so unloading a rendered chunk preserves their progress.

## Coordinates and elevation

Physical tiles are 16 world units wide and high. Each chunk contains eight tiles per axis. The world is centered around the origin and extends from tile -2048 through 2047 on each axis.

Use `world_to_int_tile`, `world_to_chunk`, and `tile_to_world` in `world_control.rs`. Chunk lookup uses Euclidean division and remainder so negative coordinates map to the correct chunk and local tile. Ordinary integer division truncates toward zero and is unsuitable at the western and southern boundaries.

Elevation is an integer terrain level, distinct from an entity's rendering Z coordinate. Heights are constrained to differ by at most one across all eight neighbors, including chunk seams. Rendering Z is used for layer ordering and Y-sorted sprites.

## Scheduling

World generation advances in bounded work batches in `WorldGenerationSet`. Gameplay input, item use, day progression, and relevant rendering wait for `world_is_ready`. See the [generation pipeline](WORLD_GENERATION.md#generation-pipeline).

Player movement input is accumulated before the fixed timestep loop. Physics integrates velocity during `FixedUpdate`; interpolation updates the rendered transform after fixed simulation. Camera follow and keyboard zoom run during `Update`.

The item dial reads input after Bevy input processing. Debug mode switching runs before the dial so developer-view number keys are not also treated as inventory selection. Held-item UI updates after Bevy's camera updates in `PostUpdate`, using the refreshed view for screen positioning.

## Rendering and water

Terrain is layered behind Y-sorted sprites. `YSortOffset` moves a sprite's sorting pivot without moving its artwork. Foliage assets cache meshes and shared materials; animated foliage uses `GrassSwayMaterial`.

Water is drawn above its bed at 30% surface opacity by default, with shoreline foam becoming more opaque. Ocean water includes sand in its underlying terrain mask; River water, including connected lake basins, includes dirt. These are rendering layers: the physical tile remains Water. Player reflections draw above water and below solid stone banks. When changing a water tile's biome at runtime, emit `DirtyTileUpdate` to refresh its bed masks.

The `F4` terrain mode scales the tilemap's vertical axis to 0.75. It does not change physical coordinates, integer heights, or implement a wall tilemap.

Each water tile references four shared grid-corner vectors. Shared ownership prevents mismatched flow along tile and chunk edges. Per-chunk `Rgba32Float` textures contain corner velocity in RG, water coverage in B, and elevation-based brightness in A. A negative brightness marks painted water. The texture includes the halo needed by dual-grid interpolation. The renderer draws a dual-grid tile that contains painted water above its bed, using the same water mesh and flow texture as the natural surface.

Water flow revisions trigger updates to visible water textures after terrain edits. The shader interpolates the corner vectors and adds looping pixel-art surface detail and shoreline foam. [World generation](WORLD_GENERATION.md#water-flow) describes the current flow policy.

## Editing terrain and extending interactions

Runtime tile edits should use `TileChange`; foliage edits should use `FoliageChange`. Their consumers update `PhysicalWorld` and emit dirty messages for the render layer. Directly changing a physical tile alone does not send those render messages. Water/non-water transitions invalidate nearby cached flow and remove obsolete river metadata at the edited tile.

`TriggerInteractionEvent` dispatches nearby `E` interactions to torches and bushes. `AttackEvent` and `EatEvent` expose item use to other systems; tree shaking consumes sword attacks. Item functionality is attached through ability components, while `ItemStack` contains type and quantity.

Systems can emit `SpawnParticles` messages to request shared Hanabi burst presets, optionally passing initial velocity and sort depth. The particle service supplies assets and cleanup; its movement emitter produces lighter walking dust and denser sprinting dust on land. See the [particle guide](PARTICLES.md) for the API and custom effect registration.

The physics module currently provides movement integration rather than terrain collision. Save/load, elevation walls, and a running creature population would require additional systems beyond the current data structures.
