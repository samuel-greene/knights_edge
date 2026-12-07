use std::collections::HashSet;

use bevy::prelude::*;

use super::{ai::*, definition::BehaviorSettings, pathfinding::*};
use crate::{
    daycycle::DayCycle,
    physics::PhysicalTranslation,
    player::Player,
    sound::PlaySound,
    tile_entities::{Interactable, TilePos, TriggerInteractionEvent},
    world_control::{tile_to_world, world_to_int_tile},
    world_generation::{FoliageType, PhysicalWorld, TileType},
    world_rendering::TileRenderingMode,
};

const COMMITTED_WAYPOINTS: usize = 5;

#[derive(Component, Debug, Default)]
pub struct Navigation {
    pub path: Vec<IVec2>,
    pub next: usize,
    pub target: Option<Entity>,
    pub goal: Option<IVec2>,
    pub expanded: usize,
    pub status: String,
    pub speed: f32,
    pub harvest_seconds: f32,
    replan_in: f32,
    previous_activity: Option<Activity>,
    wander_step: u32,
    /// Actual movement in progress survives task/target route invalidation.
    segment_goal: Option<IVec2>,
}

impl Navigation {
    pub fn remaining(&self) -> &[IVec2] {
        &self.path[self.next.min(self.path.len())..]
    }

    fn search_route(
        &self,
        world: &PhysicalWorld,
        blocked: &HashSet<IVec2>,
        start: IVec2,
        goals: &[IVec2],
        water_avoidance: f32,
    ) -> PathSearch {
        // Keep the imminent turns as well as the current direction. A changed
        // obstacle ends the commitment at the last still-reachable waypoint.
        let mut committed = Vec::new();
        if let Some(tile) = self.segment_goal {
            committed.push(tile);
        }
        for &tile in self.remaining().iter().take(COMMITTED_WAYPOINTS) {
            if committed.last() != Some(&tile) {
                committed.push(tile);
            }
        }
        let mut prefix = Vec::new();
        let mut previous = start;
        for tile in committed.into_iter().take(COMMITTED_WAYPOINTS) {
            let valid = walkable(world, blocked, tile)
                && (tile == previous
                    || ((tile - previous).abs().element_sum() == 1
                        && can_step(world, blocked, previous, tile)));
            if !valid {
                break;
            }
            prefix.push(tile);
            previous = tile;
        }
        let anchor = prefix.last().copied().unwrap_or(start);
        let mut search = find_path(world, blocked, anchor, goals, water_avoidance);
        if !prefix.is_empty() && !search.tiles.is_empty() {
            // A* includes its start; the committed prefix already ends there.
            prefix.extend(search.tiles.into_iter().skip(1));
            search.tiles = prefix;
        }
        search
    }

    fn clear(&mut self) {
        self.path.clear();
        self.next = 0;
        self.target = None;
        self.goal = None;
        self.harvest_seconds = 0.0;
    }

    fn route(&mut self, search: PathSearch, target: Option<Entity>, status: &str) {
        self.expanded = search.expanded;
        self.goal = search.tiles.last().copied();
        self.path = search.tiles;
        self.next = 0;
        self.target = target;
        self.status = if self.path.is_empty() {
            if search.limited {
                "Search budget exhausted"
            } else {
                "No reachable route"
            }
        } else {
            status
        }
        .into();
    }
}

#[derive(Resource, Default)]
pub struct NavigationObstacles(pub HashSet<IVec2>);

#[derive(Component)]
pub struct CreatureStateLabel(pub Entity);

pub fn refresh_obstacles(tiles: Query<&TilePos>, mut obstacles: ResMut<NavigationObstacles>) {
    obstacles.0 = tiles.iter().map(|tile| tile.0).collect();
}

pub(super) fn nearby_open(
    world: &PhysicalWorld,
    blocked: &HashSet<IVec2>,
    origin: IVec2,
    radius: i32,
) -> Option<IVec2> {
    let mut candidates: Vec<_> = (-radius..=radius)
        .flat_map(|y| (-radius..=radius).map(move |x| origin + IVec2::new(x, y)))
        .collect();
    candidates.sort_by_key(|p| ((p - origin).length_squared(), p.x, p.y));
    candidates
        .into_iter()
        .find(|&p| walkable(world, blocked, p) && world.get_tile(p) != Some(TileType::Water))
}

pub fn plan_creature_actions(
    time: Res<Time>,
    day: Res<DayCycle>,
    world: Res<PhysicalWorld>,
    obstacles: Res<NavigationObstacles>,
    players: Query<&PhysicalTranslation, With<Player>>,
    positions: Query<(Entity, &PhysicalTranslation, &CreatureAi)>,
    locations: Query<&PhysicalTranslation>,
    foliage: Query<(Entity, &FoliageType, &TilePos), With<Interactable>>,
    predators: Query<&Predator>,
    mut creatures: Query<(
        Entity,
        &CreatureAiState,
        &PhysicalTranslation,
        &BehaviorSettings,
        &mut Navigation,
    )>,
) {
    let blocked = &obstacles.0;
    let is_ripe = |kind: FoliageType, tile: IVec2| {
        kind == FoliageType::BerryBush
            && world.berry_growth(tile).is_some_and(|growth| growth.is_ripe(day.day))
    };
    for (entity, state, position, settings, mut nav) in &mut creatures {
        let activity_changed = nav.previous_activity != Some(state.activity);
        if activity_changed {
            nav.clear();
            nav.replan_in = 0.0;
            nav.previous_activity = Some(state.activity);
        }
        nav.speed = if matches!(state.activity, Activity::Escaping { .. }) {
            settings.flee_speed
        } else {
            settings.walk_speed
        };
        nav.replan_in -= time.delta_secs();
        if players.iter().all(|p| p.0.distance(position.0) > 768.0) {
            nav.clear();
            nav.status = "Outside simulation range".into();
            continue;
        }
        let start = world_to_int_tile(position.0);
        let target_is_ripe = nav
            .target
            .is_some_and(|entity| foliage.get(entity).is_ok_and(|(_, kind, tile)| is_ripe(*kind, tile.0)));
        if state.activity == Activity::Scheduled(DailyTask::Forage)
            && nav.target.is_some()
            && !target_is_ripe
        {
            nav.clear();
            nav.replan_in = 0.0;
        }
        if !activity_changed && nav.replan_in > 0.0 {
            continue;
        }
        nav.replan_in = 0.75;
        match state.activity {
            Activity::Scheduled(DailyTask::Forage) => {
                if target_is_ripe {
                    continue;
                }
                let mut candidates: Vec<_> = foliage
                    .iter()
                    .filter(|(_, kind, tile)| {
                        tile_to_world(tile.0).distance(position.0) <= settings.forage_radius
                            && is_ripe(**kind, tile.0)
                    })
                    .map(|(e, _, p)| (e, p.0))
                    .collect();
                candidates.sort_by_key(|(e, p)| ((p - start).length_squared(), e.to_bits()));
                nav.status = "No reachable ripe berries nearby".into();
                for (target, tile) in candidates.into_iter().take(16) {
                    let search = nav.search_route(
                        &world,
                        blocked,
                        start,
                        &DIRECTIONS.map(|d| tile + d),
                        settings.water_avoidance,
                    );
                    nav.expanded = search.expanded;
                    if !search.tiles.is_empty() {
                        nav.route(search, Some(target), "Path to berry bush");
                        break;
                    }
                }
            }
            Activity::Scheduled(DailyTask::Hunt) => {
                let Ok(predator) = predators.get(entity) else {
                    nav.clear();
                    nav.status = "No prey species configured".into();
                    continue;
                };
                let mut prey: Vec<_> = positions
                    .iter()
                    .filter(|(e, p, a)| {
                        *e != entity
                            && predator.prey_species.contains(&a.species)
                            && p.0.distance(position.0) <= settings.hunt_radius
                    })
                    .map(|(e, p, _)| (e, world_to_int_tile(p.0)))
                    .collect();
                prey.sort_by_key(|(e, p)| ((p - start).length_squared(), e.to_bits()));
                nav.status = "No reachable prey nearby".into();
                let mut route_found = false;
                for (target, tile) in prey {
                    let search = nav.search_route(
                        &world,
                        blocked,
                        start,
                        &DIRECTIONS.map(|d| tile + d),
                        settings.water_avoidance,
                    );
                    nav.expanded = search.expanded;
                    if !search.tiles.is_empty() {
                        nav.route(search, Some(target), "Tracking prey (no attack yet)");
                        route_found = true;
                        break;
                    }
                }
                if !route_found {
                    nav.clear();
                }
            }
            Activity::Escaping { predator } => {
                nav.speed = settings.flee_speed;
                let Ok(threat) = locations.get(predator) else {
                    nav.clear();
                    continue;
                };
                // Finish the chosen destination before considering another one.
                // The AI keeps Escaping active until these waypoints are done.
                if !nav.remaining().is_empty() {
                    continue;
                }
                let mut candidates: Vec<_> = (-10..=10)
                    .flat_map(|y| (-10..=10).map(move |x| start + IVec2::new(x, y)))
                    .filter(|p| {
                        (*p - start).abs().max_element() == 10 && walkable(&world, blocked, *p)
                    })
                    .collect();
                candidates.sort_by(|a, b| {
                    tile_to_world(*b)
                        .distance_squared(threat.0)
                        .total_cmp(&tile_to_world(*a).distance_squared(threat.0))
                });
                nav.status = "Escape route blocked".into();
                let mut route_found = false;
                for tile in candidates.into_iter().take(12) {
                    if tile_to_world(tile).distance(threat.0) <= position.0.distance(threat.0) {
                        continue;
                    }
                    let search =
                        nav.search_route(&world, blocked, start, &[tile], settings.water_avoidance);
                    if !search.tiles.is_empty() {
                        nav.route(search, Some(predator), "Fleeing predator");
                        route_found = true;
                        break;
                    }
                }
                if !route_found {
                    nav.clear();
                }
            }
            Activity::Scheduled(DailyTask::Wander | DailyTask::AttemptMate) => {
                if !nav.remaining().is_empty() {
                    continue;
                }
                nav.clear();
                nav.wander_step = nav.wander_step.wrapping_add(1);
                let phase = nav.wander_step as f32 * 2.399963 + entity.index_u32() as f32;
                let offset = (Vec2::new(phase.cos(), phase.sin()) * 5.0)
                    .round()
                    .as_ivec2();
                if let Some(tile) = nearby_open(&world, blocked, start + offset, 3) {
                    let search =
                        nav.search_route(&world, blocked, start, &[tile], settings.water_avoidance);
                    nav.route(search, None, "Wandering");
                }
            }
            _ => {
                nav.clear();
                nav.status = match state.activity {
                    Activity::Wary { .. } => "Watching predator",
                    Activity::Mating { .. } => "Mating",
                    Activity::Scheduled(DailyTask::Sleep) => "Sleeping",
                    Activity::Scheduled(DailyTask::Rest) => "Resting",
                    _ => "Awake",
                }
                .into();
            }
        }
    }
}

pub fn follow_paths(
    time: Res<Time<Fixed>>,
    world: Res<PhysicalWorld>,
    obstacles: Res<NavigationObstacles>,
    mut creatures: Query<(&mut PhysicalTranslation, &mut Navigation)>,
) {
    for (mut position, mut nav) in &mut creatures {
        let mut budget = nav.speed * time.delta_secs();
        while nav.next < nav.path.len() && budget > 0.0 {
            let tile = nav.path[nav.next];
            let from = world_to_int_tile(position.0);
            if !walkable(&world, &obstacles.0, tile)
                || (from != tile && !can_step(&world, &obstacles.0, from, tile))
            {
                nav.segment_goal = None;
                nav.clear();
                nav.replan_in = 0.0;
                nav.status = "Route blocked; replanning".into();
                break;
            }
            let destination = tile_to_world(tile);
            let distance = position.0.distance(destination);
            if distance <= budget {
                position.0 = destination;
                budget -= distance;
                nav.next += 1;
                nav.segment_goal = None;
            } else {
                nav.segment_goal = Some(tile);
                let step = (destination - position.0).normalize_or_zero() * budget;
                position.0 += step;
                break;
            }
        }
    }
}

pub fn harvest_at_destination(
    time: Res<Time>,
    day: Res<DayCycle>,
    mode: Res<TileRenderingMode>,
    world: Res<PhysicalWorld>,
    foliage: Query<(&FoliageType, &TilePos), With<Interactable>>,
    mut creatures: Query<(
        Entity,
        &CreatureAiState,
        &PhysicalTranslation,
        &BehaviorSettings,
        Option<&CreatureAi>,
        &mut Navigation,
    )>,
    mut interactions: MessageWriter<TriggerInteractionEvent>,
    mut sounds: MessageWriter<PlaySound>,
) {
    for (entity, state, position, settings, ai, mut nav) in &mut creatures {
        if state.activity != Activity::Scheduled(DailyTask::Forage) || !nav.remaining().is_empty() {
            nav.harvest_seconds = 0.0;
            continue;
        }
        let Some(target) = nav.target else {
            continue;
        };
        let Ok((FoliageType::BerryBush, tile)) = foliage.get(target) else {
            nav.clear();
            continue;
        };
        if position.0.distance(tile_to_world(tile.0)) > 24.0
            || !world.berry_growth(tile.0).is_some_and(|growth| growth.is_ripe(day.day))
        {
            nav.clear();
            continue;
        }
        let started = nav.harvest_seconds == 0.0 && time.delta_secs() > 0.0;
        nav.harvest_seconds += time.delta_secs();
        if started && ai.is_some_and(|ai| ai.species == super::deer::SPECIES) {
            let position = position.0 * Vec2::new(1.0, mode.vertical_scale());
            sounds.write(PlaySound::spatial("deer_eat", position, 0.45));
        }
        nav.status = format!(
            "Harvesting {:.1}/{:.2}s",
            nav.harvest_seconds, settings.harvest_seconds
        );
        if nav.harvest_seconds >= settings.harvest_seconds {
            interactions.write(TriggerInteractionEvent {
                entity: target,
                interactor: entity,
            });
            nav.clear();
            nav.replan_in = 0.0;
            nav.status = "Harvested; berries left on ground".into();
        }
    }
}

pub fn sync_creature_visuals(
    mode: Res<TileRenderingMode>,
    mut creatures: Query<(
        &PhysicalTranslation,
        &mut Transform,
        &Navigation,
        &BehaviorSettings,
        Option<&mut crate::graphics::particle_effects::MovementDustMotion>,
    )>,
    states: Query<(&Name, &CreatureAiState, &Navigation)>,
    mut labels: Query<(&CreatureStateLabel, &mut Text2d)>,
) {
    for (position, mut transform, nav, settings, dust) in &mut creatures {
        transform.translation.x = position.0.x;
        transform.translation.y = position.0.y * mode.vertical_scale();
        if let Some(mut dust) = dust {
            let direction = nav
                .remaining()
                .iter()
                .map(|&tile| tile_to_world(tile) - position.0)
                .find(|delta| delta.length_squared() > 0.0001)
                .unwrap_or(Vec2::ZERO)
                .normalize_or_zero();
            dust.velocity = direction * nav.speed * Vec2::new(1.0, mode.vertical_scale());
            dust.running = nav.speed > settings.walk_speed * 1.25;
        }
    }
    for (label, mut text) in &mut labels {
        if let Ok((name, state, nav)) = states.get(label.0) {
            let activity = match state.activity {
                Activity::Scheduled(task) => format!("{task:?}"),
                Activity::Wary { .. } => "Wary".into(),
                Activity::Escaping { .. } => "Escaping".into(),
                Activity::Mating { .. } => "Mating".into(),
            };
            let next = format!("{name} · {activity}\n{}", nav.status);
            if text.0 != next {
                text.0 = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        creatures::{CreaturePlugin, bear, deer},
        foliage::{BerryGrowth, harvest_berry_bushes, update_berry_bush_growth},
        inventory::{ActionNotification, GroundItem, ItemStack, ItemType},
        world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk, TileType},
    };
    use bevy::{asset::AssetPlugin, ecs::system::RunSystemOnce, time::TimeUpdateStrategy};

    fn spawn_ripe_foliage(commands: &mut Commands, world: &mut PhysicalWorld, tile: IVec2) {
        world.set_berry_bush(tile, BerryGrowth::mature(0));
        commands.spawn((
            FoliageType::BerryBush,
            TilePos(tile),
            Interactable { interaction_range: 1.5 },
            Transform::from_translation(tile_to_world(tile).extend(0.0)),
            Sprite::default(),
        ));
    }

    fn app() -> App {
        let mut app = App::new();
        let mut world = PhysicalWorld::default();
        for y in -4..=4 {
            for x in -4..=4 {
                world.insert_chunk(
                    IVec2::new(x, y),
                    Chunk {
                        elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    },
                );
            }
        }
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(world)
            .insert_resource(DayCycle {
                current_time: 8.0 / 24.0,
                ..default()
            })
            .insert_resource(TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(1.0 / 30.0),
            ))
            .init_resource::<TileRenderingMode>()
            .init_resource::<NavigationObstacles>()
            .init_resource::<ActionNotification>()
            .add_message::<TriggerInteractionEvent>()
            .add_message::<PlaySound>()
            .add_plugins(CreaturePlugin)
            .add_systems(
                Update,
                (
                    update_berry_bush_growth,
                    refresh_obstacles,
                    plan_creature_actions,
                    harvest_at_destination,
                    harvest_berry_bushes,
                    sync_creature_visuals,
                )
                    .chain()
                    .after(super::super::ai::update_creature_ai),
            )
            .add_systems(FixedUpdate, follow_paths);
        app.world_mut()
            .spawn((Player, PhysicalTranslation(Vec2::ZERO)));
        app
    }

    #[test]
    fn deer_dust_follows_shared_navigation_and_stops_while_resting() {
        use crate::graphics::particle_effects::{
            MovementDustEmitter, MovementDustMotion, SpawnParticles, emit_movement_dust,
        };
        let mut app = app();
        app.insert_resource(TileRenderingMode::Perspective)
            .add_message::<SpawnParticles>()
            .add_systems(Update, emit_movement_dust.after(sync_creature_visuals));
        let deer = app
            .world_mut()
            .run_system_once(|mut commands: Commands, assets: Res<AssetServer>, mut world: ResMut<PhysicalWorld>| {
                let deer = deer::definition().spawn(&mut commands, &assets, IVec2::new(1, 2));
                spawn_ripe_foliage(&mut commands, &mut world, IVec2::new(1, 6));
                deer
            })
            .unwrap();
        app.update();
        assert!(app.world().get::<MovementDustEmitter>(deer).is_some());
        let motion = app.world().get::<MovementDustMotion>(deer).unwrap();
        assert_eq!(motion.velocity, Vec2::new(0.0, 18.0));
        assert!(!motion.running);
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<SpawnParticles>>()
                .drain()
                .count(),
            1
        );
        app.world_mut().resource_mut::<DayCycle>().current_time = 12.0 / 24.0;
        app.update();
        assert_eq!(
            app.world()
                .get::<MovementDustMotion>(deer)
                .unwrap()
                .velocity,
            Vec2::ZERO
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<SpawnParticles>>()
                .drain()
                .count(),
            0
        );
        let position = app.world().get::<PhysicalTranslation>(deer).unwrap().0;
        app.world_mut().spawn((
            Predator {
                prey_species: vec![deer::SPECIES],
            },
            PhysicalTranslation(position - Vec2::X * 32.0),
        ));
        app.update();
        assert!(app.world().get::<MovementDustMotion>(deer).unwrap().running);
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<SpawnParticles>>()
                .drain()
                .count(),
            1
        );
    }

    #[test]
    fn escape_finishes_its_route_before_returning_to_wary() {
        let mut app = app();
        let creature = app
            .world_mut()
            .spawn((
                Name::new("Generic escaping AI"),
                CreatureAi::new(Species("fixture")),
                DailySchedule::new(vec![ScheduleEntry::at(0, 0, DailyTask::Rest)]),
                BehaviorSettings::default(),
                Navigation::default(),
                PhysicalTranslation(tile_to_world(IVec2::ONE)),
                Transform::default(),
            ))
            .id();
        let predator = app
            .world_mut()
            .spawn((
                Predator {
                    prey_species: vec![Species("fixture")],
                },
                PhysicalTranslation(tile_to_world(IVec2::ONE) - Vec2::new(32.0, 0.0)),
            ))
            .id();
        app.update();
        let goal = app
            .world()
            .get::<Navigation>(creature)
            .unwrap()
            .goal
            .unwrap();
        let mut finished = false;
        for _ in 0..300 {
            // Follow at wary distance without entering the escape-trigger radius.
            let position = app.world().get::<PhysicalTranslation>(creature).unwrap().0;
            app.world_mut()
                .get_mut::<PhysicalTranslation>(predator)
                .unwrap()
                .0 = position - Vec2::new(80.0, 0.0);
            app.update();
            let state = app.world().get::<CreatureAiState>(creature).unwrap();
            let nav = app.world().get::<Navigation>(creature).unwrap();
            let position = app.world().get::<PhysicalTranslation>(creature).unwrap().0;
            if state.activity == (Activity::Wary { predator }) {
                assert!(
                    position.distance(tile_to_world(goal)) < 0.01,
                    "stopped early at {position:?}, escape destination was {goal:?}"
                );
                assert!(nav.remaining().is_empty());
                finished = true;
                break;
            }
            assert_eq!(state.activity, Activity::Escaping { predator });
            assert_eq!(nav.goal, Some(goal), "unfinished escape route was extended");
        }
        assert!(
            finished,
            "escape should finish rather than continually extend its route"
        );
    }

    #[test]
    fn activity_change_keeps_any_creatures_unfinished_movement_segment() {
        let mut app = app();
        let creature = app
            .world_mut()
            .spawn((
                Name::new("Generic AI fixture"),
                CreatureAi::new(Species("fixture")),
                DailySchedule::new(vec![ScheduleEntry::at(0, 0, DailyTask::Forage)]),
                BehaviorSettings::default(),
                Navigation::default(),
                PhysicalTranslation(tile_to_world(IVec2::ONE)),
                Transform::default(),
            ))
            .id();
        app.world_mut()
            .run_system_once(|mut commands: Commands, mut world: ResMut<PhysicalWorld>| {
                spawn_ripe_foliage(&mut commands, &mut world, IVec2::new(12, 1));
            })
            .unwrap();
        for _ in 0..30 {
            app.update();
            if app
                .world()
                .get::<PhysicalTranslation>(creature)
                .unwrap()
                .0
                .x
                > 29.0
            {
                break;
            }
        }
        let position = app.world().get::<PhysicalTranslation>(creature).unwrap().0;
        assert!(position.x > 29.0 && position.x < 32.0);
        let predator = app
            .world_mut()
            .spawn((
                Predator {
                    prey_species: vec![Species("fixture")],
                },
                PhysicalTranslation(position - Vec2::new(32.0, 0.0)),
            ))
            .id();
        app.update(); // Forage -> Escaping clears the old route.
        assert_eq!(
            app.world()
                .get::<CreatureAiState>(creature)
                .unwrap()
                .activity,
            Activity::Escaping { predator }
        );
        let before = app
            .world()
            .get::<PhysicalTranslation>(creature)
            .unwrap()
            .0
            .x;
        app.update();
        let after = app
            .world()
            .get::<PhysicalTranslation>(creature)
            .unwrap()
            .0
            .x;
        assert!(
            after > before,
            "state-change replan reversed movement: {before} -> {after}"
        );
    }

    #[test]
    fn hunting_replan_keeps_forward_progress_and_next_five_waypoints() {
        for blocked_ahead in [false, true] {
            let mut app = app();
            let bear = app
                .world_mut()
                .run_system_once(|mut commands: Commands, assets: Res<AssetServer>| {
                    deer::definition().spawn(&mut commands, &assets, IVec2::new(12, 1));
                    bear::definition().spawn(&mut commands, &assets, IVec2::ONE)
                })
                .unwrap();
            app.update();
            // Past this tile's center and moving east toward the next center.
            app.world_mut()
                .get_mut::<PhysicalTranslation>(bear)
                .unwrap()
                .0 = tile_to_world(IVec2::ONE) + Vec2::new(6.0, 0.0);
            let prefix: Vec<_> = (2..=6).map(|x| IVec2::new(x, 1)).collect();
            {
                let mut nav = app.world_mut().get_mut::<Navigation>(bear).unwrap();
                nav.path = (1..=10).map(|x| IVec2::new(x, 1)).collect();
                nav.next = 1;
                nav.replan_in = 0.0;
            }
            if blocked_ahead {
                app.world_mut().spawn(TilePos(IVec2::new(3, 1)));
            }
            app.update(); // Recalculate the hunt route mid-tile.
            let before = app.world().get::<PhysicalTranslation>(bear).unwrap().0.x;
            app.update(); // Follow the recalculated route.
            let after = app.world().get::<PhysicalTranslation>(bear).unwrap().0.x;
            assert!(
                after > before,
                "replanning reversed movement: {before} -> {after}"
            );
            let nav = app.world().get::<Navigation>(bear).unwrap();
            if blocked_ahead {
                assert_eq!(nav.remaining().first(), prefix.first());
                assert!(!nav.remaining().contains(&IVec2::new(3, 1)));
            } else {
                assert_eq!(&nav.remaining()[..5], prefix.as_slice());
            }
            assert!(
                nav.remaining()
                    .windows(2)
                    .all(|pair| (pair[1] - pair[0]).abs().element_sum() == 1)
            );
        }
    }

    #[test]
    fn deer_routes_to_ripe_bush_and_leaves_three_berries_on_ground() {
        for water_avoidance in [0.0, 8.0] {
            let mut app = app();
            app.world_mut()
                .resource_mut::<PhysicalWorld>()
                .set_tile(IVec2::new(3, 1), TileType::Water);
            let deer = app
                .world_mut()
                .run_system_once(|mut commands: Commands, assets: Res<AssetServer>, mut world: ResMut<PhysicalWorld>| {
                    let deer = deer::definition().spawn(&mut commands, &assets, IVec2::ONE);
                    spawn_ripe_foliage(&mut commands, &mut world, IVec2::new(6, 1));
                    deer
                })
                .unwrap();
            app.world_mut()
                .get_mut::<BehaviorSettings>(deer)
                .unwrap()
                .water_avoidance = water_avoidance;
            let mut entered_water = false;
            let start = app.world().get::<PhysicalTranslation>(deer).unwrap().0;
            for _ in 0..300 {
                app.update();
                let position = app.world().get::<PhysicalTranslation>(deer).unwrap().0;
                entered_water |= app
                    .world()
                    .resource::<PhysicalWorld>()
                    .get_tile(world_to_int_tile(position))
                    == Some(TileType::Water);
            }
            assert!(!app.world().resource::<PhysicalWorld>()
                .berry_growth(IVec2::new(6, 1)).unwrap().is_ripe(0));
            let position = app.world().get::<PhysicalTranslation>(deer).unwrap().0;
            assert!(position.distance(start) > 16.0);
            assert!(position.distance(tile_to_world(IVec2::new(6, 1))) <= 24.0);
            let world = app.world_mut();
            let berries: usize = world
                .query_filtered::<&ItemStack, With<GroundItem>>()
                .iter(world)
                .filter(|stack| stack.kind == ItemType::Berry)
                .map(|stack| stack.count)
                .sum();
            assert_eq!(berries, 3);
            assert_eq!(entered_water, water_avoidance == 0.0);
        }
    }

    #[test]
    fn bear_hunts_and_close_predator_interrupts_deer_then_sleep_stops_both() {
        let mut app = app();
        let (deer, bear) = app
            .world_mut()
            .run_system_once(|mut commands: Commands, assets: Res<AssetServer>| {
                let deer = deer::definition().spawn(&mut commands, &assets, IVec2::ONE);
                let bear = bear::definition().spawn(&mut commands, &assets, IVec2::new(12, 1));
                (deer, bear)
            })
            .unwrap();
        app.update();
        assert_eq!(
            app.world()
                .get::<CreatureAiState>(bear)
                .unwrap()
                .scheduled_task,
            DailyTask::Hunt
        );
        assert_eq!(
            app.world().get::<Navigation>(bear).unwrap().target,
            Some(deer)
        );
        let bear_start = app.world().get::<PhysicalTranslation>(bear).unwrap().0;
        for _ in 0..30 {
            app.update();
        }
        assert!(
            app.world()
                .get::<PhysicalTranslation>(bear)
                .unwrap()
                .0
                .distance(bear_start)
                > 8.0
        );
        let deer_position = app.world().get::<PhysicalTranslation>(deer).unwrap().0;
        app.world_mut()
            .get_mut::<PhysicalTranslation>(bear)
            .unwrap()
            .0 = deer_position + Vec2::new(32.0, 0.0);
        app.update();
        assert_eq!(
            app.world().get::<CreatureAiState>(deer).unwrap().activity,
            Activity::Escaping { predator: bear }
        );
        assert_eq!(app.world().get::<Navigation>(deer).unwrap().speed, 64.0);
        assert!(
            !app.world()
                .get::<Navigation>(deer)
                .unwrap()
                .remaining()
                .is_empty()
        );
        app.world_mut().resource_mut::<DayCycle>().current_time = 14.0 / 24.0;
        app.update();
        assert_eq!(
            app.world()
                .get::<CreatureAiState>(bear)
                .unwrap()
                .scheduled_task,
            DailyTask::Hunt
        );
        app.world_mut()
            .get_mut::<PhysicalTranslation>(bear)
            .unwrap()
            .0 = Vec2::splat(400.0);
        app.world_mut().resource_mut::<DayCycle>().current_time = 20.0 / 24.0;
        // A pending escape finishes even when the clock advances to Sleep.
        for _ in 0..300 {
            app.update();
        }
        app.update();
        for entity in [deer, bear] {
            assert_eq!(
                app.world().get::<CreatureAiState>(entity).unwrap().activity,
                Activity::Scheduled(DailyTask::Sleep)
            );
            assert!(
                app.world()
                    .get::<Navigation>(entity)
                    .unwrap()
                    .remaining()
                    .is_empty()
            );
        }
    }
}
