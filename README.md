# Knights Edge

Knights Edge is a Rust and Bevy pixel-art exploration sandbox. Explore a procedural archipelago with meandering rivers, lakes, distinct biomes, dense vegetation, animated water, weather, and a day/night cycle.

The project is a playable prototype. Terrain generation, rendering, exploration, item interactions, and developer tools are the main implemented systems. Cliff walls, save/load, and a populated creature simulation are not implemented or enabled.

## Run the game

You need a Rust toolchain with Cargo and Rust 2024 edition support, a native compiler/linker for your platform, and a desktop environment capable of running Bevy's graphics and audio backends. The initial build needs network access to fetch dependencies, including the Git dependency on `bevy_light_2d`.

Run from the repository root so the game can find `assets/`:

```sh
cargo run --locked
```

For an optimized build:

```sh
cargo run --release --locked
```

By default, each launch generates a new session using the fixed terrain seed. The complete 4096 × 4096 tile world is generated before exploration begins; a progress map remains responsive while generation runs. World-generation changes require restarting the game.

For fast development, launch the tiny debug world:

```sh
cargo run --locked -- --debug-world
```

For faster recompilation after code changes, use `cargo dev -- --debug-world` (or `cargo dev-build` to compile only). These aliases enable Bevy dynamic linking; the first build prepares the shared engine library. See the [development guide](docs/DEVELOPMENT.md#faster-compilation-during-development).

This uses a 128 × 128 tile island with all eleven biomes, a winding river connected to a lake and ocean, and a clear plains spawn. It generates 256 chunks instead of 262,144. Biomes are arranged as predictable test patches; this mode is for testing gameplay and rendering rather than archipelago generation. Omit the flag to return to the normal world. See the [layout guide](docs/WORLD_GENERATION.md#tiny-debug-world).

For prop and structure work, `cargo dev -- --ocean-world` opens the world editor on a blank 4096 × 4096 tile ocean. See the [world editor controls](docs/PLAYING.md#world-editor).

## Controls at a glance

| Input | Action |
| --- | --- |
| `W A S D` or arrow keys | Move |
| Left `Shift` | Sprint |
| Hold `+` / `=` or numpad `+` | Zoom in |
| Hold `-` or numpad `-` | Zoom out |
| Mouse wheel or `1`–`9`, `0` | Select an inventory item |
| Left click or `Space` | Use the selected item's primary action |
| Right click | Consume food, place a torch, or plant a seed |
| `E` | Interact with a nearby torch or berry bush |
| `Q` | Drop one selected item |
| `F1` / `F2` / `F3` | Normal / debug / developer display |
| `F4` | Toggle the terrain's compressed vertical projection |
| `F5` | Open or close the world editor |

The left gamepad stick also supports movement. In `F3` mode, number keys select diagnostic views instead of inventory slots. See the [playing guide](docs/PLAYING.md) for developer shortcuts and item details.

## Documentation

| Guide | Contents |
| --- | --- |
| [Playing](docs/PLAYING.md) | Controls, items, berry bushes, exploration, and diagnostic views |
| [Architecture](docs/ARCHITECTURE.md) | Modules, world data, scheduling, rendering, and simulation |
| [World generation](docs/WORLD_GENERATION.md) | Islands, height constraints, rivers, water flow, and tuning |
| [Particles](docs/PARTICLES.md) | Spawn Hanabi effects from systems, customize presets, and tune running dust |
| [Development](docs/DEVELOPMENT.md) | Build commands, testing, assets, and common problems |

## Tests

Run the complete suite, including the expensive full-world integration test:

```sh
cargo test --locked
```

For a shorter development pass:

```sh
cargo test --locked -- --skip complete_archipelago_has_mainlands_nearby_islets_and_local_rivers
```

The [development guide](docs/DEVELOPMENT.md) explains when to run the full-world check and how to work offline once dependencies are cached.
