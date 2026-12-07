# Playing Knights Edge

[Documentation home](../README.md)

## Start a session

Launch with `cargo run --locked` from the repository root. Wait for generation to reach `Ready`; movement, item actions, and the day/night clock are gated until the world is prepared.

For a quick testing session, use `cargo run --locked -- --debug-world`. This starts a tiny island with every biome, a connected river and lake, ocean, and a clear spawn; see the [debug layout](WORLD_GENERATION.md#tiny-debug-world).

The player starts near the world origin with an iron sword and 75 of 100 health. The inventory holds up to ten item stacks. Progress is held in memory for the current session; closing and reopening the game resets it.

## Movement and camera

| Input | Behavior |
| --- | --- |
| `W A S D` or arrow keys | Move in eight directions |
| Left gamepad stick | Move; an active stick takes priority over keyboard direction |
| Left `Shift` | Sprint at 1.8 times normal movement speed |
| Hold `+` / `=` or numpad `+` | Smoothly zoom in |
| Hold `-` or numpad `-` | Smoothly zoom out |
| `F4` | Switch between standard terrain and a view with its vertical axis compressed to 75% |

Water reduces movement speed. The camera follows the player with smoothing, and terrain chunks are loaded to cover the current view. Zoom affects the world view while the interface remains at its normal size.

Terrain heights currently describe elevation data. They do not create solid cliff walls or prevent movement between elevations. The `F4` view changes the terrain's visual projection.

## Inventory and actions

Use the mouse wheel to move through the item dial. Number-row and numpad keys `1`–`9` select the first nine slots; `0` selects the tenth. Number-key selection is reserved for diagnostics while developer mode is active, but mouse-wheel selection still works.

Left click or `Space` performs the selected item's primary action. Right click activates food, torch placement, or seed planting. Attacks use the player's facing direction rather than aiming at the cursor. Press `Q` to drop one item from the selected stack.

Ground items are collected automatically when nearby and their pickup delay has elapsed. Dropped items have a 1.5-second delay before they can be collected again. Matching stacks merge up to their stack limit.

| Item | Stack limit | Implemented action |
| --- | --- | --- |
| Iron Sword | 1 | Directional swing: 20 damage, with a 0.35-second cooldown |
| Red Apple | 16 | Restore 20 health |
| Wild Berry | 32 | Restore 10 health |
| Berry Seed | 32 | Plant a berry bush on an unoccupied grass or dirt tile ahead of the player |
| Health Potion | 8 | Restore 50 health |
| Stone | 64 | Short-range attack: 5 damage, with a 0.5-second cooldown |
| Plant Fiber | 99 | Inventory item; no ability or crafting recipe is currently attached |
| Torch | 16 | Place a lit torch on the tile ahead of the player |

Only the sword is in the starting inventory. Wild bushes provide berries; the other item types exist in code and can be spawned through the item helpers. A complete acquisition or crafting loop for every item is not implemented. Food and potions are not consumed when health is already full.

Sword swings can shake nearby trees. A placeholder deer and bear spawn near the player; the bear tracks deer but does not attack yet. Fireflies remain disabled.

## Berry bushes and torches

Press `E` near a fruiting berry bush to harvest three berries. Fruit drops into the world for automatic pickup. Bushes have six visual states, and natural bushes start at varied ages.

A planted bush's first fruit takes 9–11 in-game days, depending on its tile. Later harvests take 1–3 days to regrow. The notification after interacting with a growing bush reports its remaining time. One full day/night cycle lasts 60 seconds after generation, with the session initially partway through a day.

To plant, select a berry seed and use either mouse button or `Space`. The tile ahead must be grass, lush grass, tundra grass, dry grass, or dirt, with no foliage or prop occupying it. Seeds are not included in the default starting inventory.

Select a torch item and use either mouse button or `Space` to place it. Press `E` near a placed torch to toggle its light. Interaction handles one object in range per press; it does not provide a target-selection interface.

## Exploration and environment

The world has five main island groups, nearby islets, beaches, and temperate, arid, and tundra climates. Rivers meander from inland sources, form irregular lake basins, and join older channels. River channels only widen at confluences: the combined width is the sum of the incoming widths and continues downstream along the saved route.

The minimap shows nearby terrain, water depth, and the player marker. Vegetation includes trees, flowers, grass clumps, and wild berry bushes. Rain, ambient particles, foliage sway, shadows, and player reflections provide environmental effects. Weather starts in the raining state; there is no player weather-toggle control.

## Developer controls

| Input | Diagnostic behavior |
| --- | --- |
| `F1` | Normal display; hide diagnostic panels |
| `F2` | FPS, player/world diagnostics, and sound cue labels |
| `F3` | Developer display, including a frame-time graph |
| `F3`, then `1` or numpad `1` | World-generation and biome map |
| `F3`, then `2` or numpad `2` | Z-layer view |
| `F3`, then `4` or numpad `4` | Creature AI: routes, targets, state, search cost, harvest progress |
| `F6` / `F7` / `F8` in the AI view | Pause/resume day clock / advance one hour / jump to 08:00 |
| `F3`, then `3` or numpad `3` | Integer-height tile outlines |
| Hold `F` while moving | Debug traversal at twelve times the terrain's sprint speed; camera follows immediately |
| `H` | Apply 15 damage to the player to test healing |

The height-outline palette repeats every six levels. It distinguishes neighboring levels rather than assigning a unique color to every possible height. The world map uses a representative biome per chunk, so narrow rivers can be hidden by the surrounding majority biome.

## World editor

Run `cargo dev -- --ocean-world` to open the editor on a 4096 × 4096 tile ocean with no scenery or demo creatures. The **PNG sprite** brush starts selected. Press **F5** to open the editor in the normal archipelago or the tiny island (`cargo dev -- --debug-world`).

1. Enter a template name. Click **Pick origin**, then click a spot in the world. You can move the preview later by picking another origin.
2. Choose a brush. Left-drag to paint and right-drag to erase that layer. Each tile can hold ground, water, and one prop, within 12 tiles of the origin in each direction. **Water** adds a translucent surface over the ground. You can paint the bed independently or erase the painted water to reveal it. **Clear foliage** removes vegetation without changing the ground or water.
3. For custom art, put a PNG under `assets/` and enter its relative path, such as `textures/my_prop.png`. The **PNG sprite** brush draws props above the surface. Choose **Underwater PNG sprite** to draw the art beneath water. Sprites are decorative and draw at their native pixel size with the bottom center anchored to their tile.
4. Set the land biome and spawn chance, then click **Save template**. At 0%, the template stays available in the editor and skips generation. A higher chance lets the generator try to fit it once per 64 × 64 tile region. All edited tiles must fit on dry land in the chosen biome, within one elevation level and clear of other templates and the starting area.

The ocean canvas supports ground and prop previews directly on water. The archipelago and tiny island preview on dry, unoccupied tiles. Red outlines mark blocked edits. **F5** restores the original scene and keeps the draft available for the session. Saved templates live in `assets/configs/world_templates.json` and can generate in the archipelago and tiny island on the next launch. Keep the referenced PNGs with the catalog when sharing it.
