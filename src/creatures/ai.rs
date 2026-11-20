//! Schedule-based creature AI. Resolves intent; world behavior consumes these
//! states separately in `behavior`.

use bevy::prelude::*;

use crate::{daycycle::DayCycle, physics::PhysicalTranslation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DailyTask {
    Wake,
    Forage,
    Hunt,
    Rest,
    Wander,
    AttemptMate,
    Sleep,
}

#[derive(Debug, Clone, Copy)]
pub struct ScheduleEntry {
    pub minute_of_day: u16,
    pub task: DailyTask,
}

impl ScheduleEntry {
    pub fn at(hour: u16, minute: u16, task: DailyTask) -> Self {
        assert!(hour < 24 && minute < 60);
        Self {
            minute_of_day: hour * 60 + minute,
            task,
        }
    }
}

/// Repeats every day. Each entry lasts until the next, including across midnight.
#[derive(Component, Debug, Clone)]
pub struct DailySchedule {
    entries: Vec<ScheduleEntry>,
}

impl DailySchedule {
    pub fn new(mut entries: Vec<ScheduleEntry>) -> Self {
        assert!(
            !entries.is_empty(),
            "a daily schedule needs at least one task"
        );
        assert!(entries.iter().all(|entry| entry.minute_of_day < 1440));
        entries.sort_by_key(|entry| entry.minute_of_day);
        assert!(
            entries
                .windows(2)
                .all(|pair| pair[0].minute_of_day != pair[1].minute_of_day),
            "daily tasks must have distinct start times"
        );
        Self { entries }
    }

    pub fn task_at(&self, day_fraction: f32) -> DailyTask {
        let minute = day_fraction.rem_euclid(1.0) * 1440.0;
        self.entries
            .iter()
            .rev()
            .find(|entry| f32::from(entry.minute_of_day) <= minute)
            .unwrap_or_else(|| self.entries.last().unwrap())
            .task
    }
}

/// A shared species identifier allows schedules to work for any creature type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Species(pub &'static str);

/// Attach alongside a DailySchedule. Distances use physical world units.
#[derive(Component, Debug, Clone)]
#[require(CreatureAiState, PhysicalTranslation)]
pub struct CreatureAi {
    pub species: Species,
    pub wary_distance: f32,
    pub escape_distance: f32,
    pub mate_distance: f32,
    /// Prototype compatibility: same species and both available. Future biology
    /// can update this flag without changing daily schedules.
    pub mating_available: bool,
}

impl CreatureAi {
    pub fn new(species: Species) -> Self {
        Self {
            species,
            wary_distance: 128.0,
            escape_distance: 48.0,
            mate_distance: 32.0,
            mating_available: true,
        }
    }
}

/// A predator need not have its own schedule. Attach a PhysicalTranslation too.
#[derive(Component, Debug, Clone)]
pub struct Predator {
    pub prey_species: Vec<Species>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Scheduled(DailyTask),
    Wary { predator: Entity },
    Escaping { predator: Entity },
    Mating { partner: Entity },
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreatureAiState {
    /// Continues following the clock even while an event overrides activity.
    pub scheduled_task: DailyTask,
    pub activity: Activity,
}

impl Default for CreatureAiState {
    fn default() -> Self {
        Self {
            scheduled_task: DailyTask::Sleep,
            activity: Activity::Scheduled(DailyTask::Sleep),
        }
    }
}

#[derive(Message, Debug)]
pub struct CreatureAiStateChanged {
    pub entity: Entity,
    pub previous: CreatureAiState,
    pub current: CreatureAiState,
}

pub(super) fn update_creature_ai(
    clock: Res<DayCycle>,
    mut creatures: Query<(
        Entity,
        &CreatureAi,
        &DailySchedule,
        &PhysicalTranslation,
        &mut CreatureAiState,
    )>,
    predators: Query<(Entity, &Predator, &PhysicalTranslation)>,
    navigation: Query<&super::behavior::Navigation>,
    mut transitions: MessageWriter<CreatureAiStateChanged>,
) {
    // Snapshot decisions before pairing: neither query order nor a partner's
    // previous-frame activity should affect mutual eligibility.
    let mut agents = Vec::new();
    let mut states = Vec::new();
    for (entity, ai, schedule, position, current) in &creatures {
        let task = schedule.task_at(clock.current_time);
        let nearest = predators
            .iter()
            .filter(|(other, predator, _)| {
                *other != entity && predator.prey_species.contains(&ai.species)
            })
            .map(|(other, _, location)| (other, position.0.distance(location.0)))
            .filter(|(_, distance)| *distance <= ai.wary_distance.max(ai.escape_distance))
            .min_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then_with(|| a.0.to_bits().cmp(&b.0.to_bits()))
            });
        let finishing_escape = match current.activity {
            Activity::Escaping { predator } => {
                predators.contains(predator)
                    && navigation.get(entity).is_ok_and(|nav| {
                        nav.target == Some(predator) && !nav.remaining().is_empty()
                    })
            }
            _ => false,
        };
        let activity = match nearest {
            Some((predator, distance)) if distance <= ai.escape_distance => {
                Activity::Escaping { predator }
            }
            _ if finishing_escape => current.activity,
            Some((predator, _)) => Activity::Wary { predator },
            None => Activity::Scheduled(task),
        };
        agents.push((entity, ai.clone(), position.0));
        states.push(CreatureAiState {
            scheduled_task: task,
            activity,
        });
    }

    // Simple O(n²) prototype search. Nearest pairs win, with stable entity-ID
    // tie breaks. Each creature has at most one mutually assigned partner.
    let mut pairs = Vec::new();
    for (a, (_, ai, position)) in agents.iter().enumerate() {
        if !ai.mating_available || states[a].activity != Activity::Scheduled(DailyTask::AttemptMate)
        {
            continue;
        }
        for b in a + 1..agents.len() {
            let (_, other, other_position) = &agents[b];
            let distance = position.distance(*other_position);
            if other.mating_available
                && ai.species == other.species
                && states[b].activity == Activity::Scheduled(DailyTask::AttemptMate)
                && distance <= ai.mate_distance.min(other.mate_distance)
            {
                let ids = (agents[a].0.to_bits(), agents[b].0.to_bits());
                pairs.push((distance, ids.0.min(ids.1), ids.0.max(ids.1), a, b));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    for (_, _, _, a, b) in pairs {
        if states[a].activity == Activity::Scheduled(DailyTask::AttemptMate)
            && states[b].activity == Activity::Scheduled(DailyTask::AttemptMate)
        {
            states[a].activity = Activity::Mating {
                partner: agents[b].0,
            };
            states[b].activity = Activity::Mating {
                partner: agents[a].0,
            };
        }
    }

    for ((entity, _, _), next) in agents.into_iter().zip(states) {
        let (_, _, _, _, mut current) = creatures.get_mut(entity).unwrap();
        if *current != next {
            transitions.write(CreatureAiStateChanged {
                entity,
                previous: *current,
                current: next,
            });
            *current = next;
        }
    }
}
