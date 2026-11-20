# Creature AI prototype

`CreaturePlugin` resolves schedule-based intent every Update, after the day clock.
The game spawns one deer and one bear near the player after world generation,
with state/action labels above each animal. Deer use directional sprite-sheet
animations; the bear still uses an `unknown_asset.png` placeholder.
Deer seek reachable, ripe bushes during Forage, follow four-way A* routes, spend
1.25 seconds harvesting, and leave three berries on the ground. Bears track deer
during Hunt; attacks and damage are not implemented yet. The existing day clock starts
paused at 06:00; enable `DayCycle.enabled` or set `current_time` to exercise it.

Press **F3, then 4** for AI diagnostics: routes, goals, targets, search expansion
counts, actions, harvest progress, and clock state. In this pane, **F6** toggles
the clock, **F7** advances one hour, and **F8** jumps to 08:00. Movement and
harvesting continue while the day clock is paused, allowing one scheduled task
to be inspected without the next task interrupting it.

Spawning prefers a reachable ripe natural bush within 20 tiles of the player.
If none exists, a mature demonstration bush is placed on a reachable open tile.
The bear starts on connected land 16–24 tiles from the deer, with a closer fallback
on small islands. Paths prefer dry terrain and avoid
unloaded terrain, tree/rock/cactus foliage, tile entities, and elevation changes
greater than one level. Searches are capped at 4096 expansions and 48 tiles from
their start; nearby foraging considers up to 16 ripe targets within 24 tiles.
Animals outside 48 tiles of the player stop navigating. Periodic hunt and escape
replans keep the next five reachable waypoints, then search for a new route from
the end of that segment. This preserves movement and upcoming turns instead of
returning to the current tile's center. New obstacles shorten the committed
segment. Task changes and invalid targets clear the old route, but the shared
navigation module retains the unfinished movement segment and finishes it before
joining a newly planned route. Blocked segments are discarded immediately. This
applies to all species and all moving tasks, including wandering and escaping.

## Adding creatures

Each species owns its definition and schedule in a separate module:

- `src/creatures/deer.rs`: herbivore definition, berry-foraging schedule, movement,
  water preference, and appearance.
- `src/creatures/bear.rs`: predator definition, hunting schedule, prey species,
  movement, water preference, and appearance.
- `src/creatures/definition.rs`: shared spawn interface and behavior settings.
- `src/creatures/demo.rs`: placement of the demonstration pair and fallback bush.
- `src/creatures/ai.rs`, `behavior.rs`, and `pathfinding.rs`: shared state resolution,
  task actions, movement, and weighted A*. These do not check species names.

To add another creature, copy either species file, change its `SPECIES`,
`definition()`, and `schedule()`, and declare its module in `src/creatures.rs`.
Spawn it using the same interface:

```rust
use crate::creatures::{deer, bear};

deer::definition().spawn(&mut commands, &asset_server, IVec2::new(3, 0));
bear::definition().spawn(&mut commands, &asset_server, IVec2::new(20, 0));
```

A definition supplies its name, AI senses, schedule, behavior settings, appearance,
HUD label, and optional predator settings. A predator's `prey_species` list uses
species-module identifiers such as `deer::SPECIES`. Shared tasks are reusable:
Forage seeks ripe bushes, Hunt tracks configured prey, and Wander chooses nearby
destinations. New combinations of these tasks need no edits to shared behavior.
For scheduler-only entities, use the definition's `ai` and `schedule` fields
without invoking its visual `spawn` method; see `ai_prototype.rs`.

### Water preference

`BehaviorSettings.water_avoidance` is per creature, defined in each species file
and shown in F3 → 4. Land costs 1 per tile; water costs `1 + water_avoidance`.
Zero removes the preference, while larger values favor longer dry routes. Deer
start at 8 and bears at 4. Water remains traversable even with a high preference,
subject to the same obstacles, elevation limits, and bounded search as land.
Movement speed is unchanged by water. Negative scalar values are treated as zero.

`CreatureAiState` is inserted automatically. Consumers can read its current
`activity`, or read `CreatureAiStateChanged` messages for transitions. The
`scheduled_task` keeps advancing even during an interruption.

The deer schedule repeats daily:

| Start | Task (until next entry) |
| --- | --- |
| 07:00 | Wake |
| 08:00 | Forage |
| 12:00 | Rest |
| 14:00 | Wander |
| 15:00 | AttemptMate |
| 19:30 | Sleep (through midnight until 07:00) |

`bear::schedule()` uses Hunt at 08:00, 12:00, 14:00, and 15:00, preserving the
current bear behavior. Wake and Sleep match the deer schedule.

Custom schedules use `DailySchedule::new(vec![ScheduleEntry::at(hour, minute, task), ...])`.
Entries are sorted, must be nonempty, and cannot share a start time.

Priority is **Escaping > Wary > Mating > scheduled task**. A predator hunting
the creature's species causes Wary within 128 world units, or Escaping within
48. Both distances are configurable per creature. The nearest predator wins. Once an escape route
is selected, the creature stays in Escaping until it reaches that destination,
even after leaving the escape-trigger or wary radius. Then it becomes Wary if a
predator remains nearby, or resumes its scheduled task otherwise. A predator
still within the escape radius triggers another escape. New close threats can
retarget immediately; blocked routes or a despawned predator cancel the existing
commitment. This rule is shared by all creature species.

Mating requires the same species, `mating_available` on both creatures, both
schedules in AttemptMate, no threat to either, and distance within both creatures'
mate radii (32 units by default). Nearest pairs win; entity IDs break ties. Pairs
are mutual and exclusive. Mating ends immediately if eligibility changes; there
is no mating duration, completion, cooldown, or offspring yet. Compatibility is
deliberately limited to species and availability for this prototype.

No state has a minimum duration or threat hysteresis yet. Proximity searches are
quadratic and intended for small prototype populations, pending a spatial index.

Run `cargo run --locked -- --creature-ai-prototype` for a headless walkthrough of
the actual Rust scheduler with three deer and a predator, including exclusive
pairing, unavailable mates, interruptions during sleep, and the next morning.

Open `src/creatures/ai_prototype.html` directly to explore the proposed rules with
two deer and a predator. This standalone, throwaway walkthrough mirrors the rules;
the Rust module is the game implementation. Neither shell nor rules have been
validated as final gameplay yet.


## Animal sprite-sheet animations

`src/creatures/animation.rs` provides shared four-cardinal animation playback.
Each sheet has four rows, one per direction, with animation frames across columns.
A species supplies an `AnimalAnimationSet` through
`CreatureAppearance.animations: Some(&ANIMATIONS)`. See `deer.rs` for a complete
example: it declares 32×32 frames, rows ordered South/North/West/East, and:

| Clip | Columns | Frames per second | Playback |
| --- | --- | --- | --- |
| Idle | 4 | 5 | Loop |
| Walk | 6 | 8 | Loop |
| Run | 6 | 12 | Loop |
| Hurt | 4 | 10 | Once, then return to locomotion |
| Death | 7 | 8 | Hold the final frame |

The player selects Walk from a moving path and Run while escaping or moving at
more than 1.25× walking speed. Idle is used while stopped, preserving facing.
Facing follows physical navigation, so camera movement, perspective scaling, and
frames between fixed simulation ticks do not change it. Direction changes keep
animation progress; changes between clips start at the beginning of the new clip.

Optional Forage, Sleep, and Mate clips are selected for harvesting, sleeping,
and mating. Missing clips fall back to Idle; a missing Run clip tries Walk first.
Images and grid layouts are shared across animals. `CreatureAppearance.size` is
the rendered frame height in world units; frame aspect ratio is preserved.
F3 → 4 displays the selected clip, facing, and zero-based frame column.

For another animal, copy the `ANIMATIONS` declaration from `deer.rs`, set its
frame dimensions and row order, and list each sheet's image path, column count,
FPS, and playback mode. Add that set to its appearance. Idle is required; the
other clips are optional. No species checks or changes to the shared player are
needed.

Gameplay can trigger explicit clips through the player's shared interface:

```rust
// On a creature's AnimalAnimationPlayer:
player.play(AnimalAnimation::Hurt);
player.play(AnimalAnimation::Death);
player.resume_locomotion();
```

`play` returns false if the species has no such clip and retriggers an available
clip from its beginning. Hurt/death are registered animation hooks; creature
health, attacks, and death lifecycle logic do not yet trigger them automatically.
Playing a clip changes presentation, not navigation or gameplay state.


## Movement dust

Species opt into shared movement dust through `CreatureAppearance.movement_dust`.
Deer enable `Some(MovementDustEmitter::default())`; other species can copy that
setting. Shared navigation supplies motion and running speed, including terrain
projection, and stops emission when resting or stationary. The generic emitter
checks physical terrain to suppress dust on water. Each animal has an independent
cooldown and can customize walking/running intervals, offsets, and inherited
velocity. See `docs/PARTICLES.md` for the reusable emitter interface.
