use bevy::{prelude::*, sprite::Anchor};
use bevy_light_2d::light::PointLight2d;

use crate::{
    daycycle::DayCycle,
    graphics::shadow::Shadow,
    inventory::{ActionNotification, ItemType, spawn_ground_item},
    noise::white_noise_2d,
    player::Player,
    world_control::{world_to_chunk, world_to_int_tile},
    world_generation::CHUNK_SIZE,
    world_rendering::systems::y_sort_z,
};

/// The six sprites supplied for a berry bush, in chronological order.
pub const BERRY_BUSH_SPRITES: [&str; 6] = [
    "textures/berry_bush/stage_1.png",
    "textures/berry_bush/stage_2.png",
    "textures/berry_bush/stage_3.png",
    "textures/berry_bush/stage_4.png",
    "textures/berry_bush/adult_bare.png",
    "textures/berry_bush/adult_fruit.png",
];

const BERRY_FIRST_HARVEST_DAY: u32 = 10;
const BERRY_REGROWTH_DAYS: u32 = 2;
const BERRIES_PER_HARVEST: usize = 3;
/// Tile entities are simulated in a 7×7 chunk square around the player.
const SIMULATION_DISTANCE_CHUNKS: i32 = 3;

pub struct TileEntityPlugin;

impl Plugin for TileEntityPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<TriggerInteractionEvent>()
            .init_resource::<TileEntitySimulation>()
            .add_systems(Startup, setup_demo_tile_entities)
            .add_systems(Update, update_tile_entity_simulation.before(handle_interaction_input))
            .add_systems(
                Update,
                (
                    handle_interaction_input.run_if(crate::world_generation::world_is_ready),
                    sync_tile_pos_to_transform,
                    toggle_torches,
                    update_berry_bush_growth,
                    harvest_berry_bushes,
                    update_torch_flicker,
                ).chain(),
            );
    }
}

// --- CORE TILE ENTITY COMPONENTS ---

#[derive(Component, Debug, Clone, Copy)]
pub struct TilePos(pub IVec2);

fn sync_tile_pos_to_transform(
    mut query: Query<(&TilePos, &mut Transform), Changed<TilePos>>,
) {
    for (tile_pos, mut transform) in &mut query {
        let world_pos = tile_pos.0.as_vec2() * 16.0 + Vec2::splat(8.0);
        transform.translation.x = world_pos.x;
        transform.translation.y = world_pos.y;
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct Interactable {
    pub interaction_range: f32,
}

/// Identifies a world object whose rendering and behavior are gated by the
/// player's simulation distance.
#[derive(Component)]
pub struct SimulationTileEntity;

#[derive(Component)]
pub struct SimulationActive;

#[derive(Resource, Default)]
struct TileEntitySimulation {
    player_chunk: Option<IVec2>,
}

fn update_tile_entity_simulation(
    mut simulation: ResMut<TileEntitySimulation>,
    player: Query<&Transform, With<Player>>,
    added_entities: Query<(), Added<SimulationTileEntity>>,
    mut entities: Query<
        (Entity, &TilePos, &mut Visibility, Option<&SimulationActive>),
        With<SimulationTileEntity>,
    >,
    mut commands: Commands,
) {
    let Ok(player_transform) = player.single() else {
        return;
    };
    let player_chunk = world_to_chunk(player_transform.translation.xy());
    let player_changed_chunks = simulation.player_chunk != Some(player_chunk);
    if !player_changed_chunks && added_entities.is_empty() {
        return;
    }
    simulation.player_chunk = Some(player_chunk);

    for (entity, tile_pos, mut visibility, active) in &mut entities {
        let entity_chunk = tile_pos.0.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let distance = (entity_chunk - player_chunk).abs();
        let should_simulate = distance.x <= SIMULATION_DISTANCE_CHUNKS
            && distance.y <= SIMULATION_DISTANCE_CHUNKS;

        match (should_simulate, active.is_some()) {
            (true, false) => {
                commands.entity(entity).insert(SimulationActive);
                *visibility = Visibility::Inherited;
            }
            (false, true) => {
                commands.entity(entity).remove::<SimulationActive>();
                *visibility = Visibility::Hidden;
            }
            (false, false) => *visibility = Visibility::Hidden,
            (true, true) => {}
        }
    }
}

// --- SPECIFIC TILE ENTITY COMPONENTS ---

#[derive(Component, Debug)]
pub struct Torch {
    pub lit: bool,
    pub flicker_phase: f32,
}

#[derive(Component)]
pub struct TorchLight;

#[derive(Component, Debug)]
pub struct BerryBush {
    planted_on_day: u32,
    starting_age_days: u32,
    next_harvest_day: u32,
    regrowth_days: u32,
    has_fruit: bool,
    displayed_sprite: usize,
}

fn berry_growth_days(tile_pos: IVec2) -> (u32, u32) {
    // Each bush gets a stable pace: first fruit varies from 9–11 days and
    // later harvests take 1–3 days. Coordinate-based noise keeps this stable
    // across frames and chunk reloads.
    let first_fruit = BERRY_FIRST_HARVEST_DAY - 1
        + (white_noise_2d(tile_pos.x.wrapping_add(211), tile_pos.y.wrapping_sub(97)) * 3.0) as u32;
    let regrowth = BERRY_REGROWTH_DAYS - 1
        + (white_noise_2d(tile_pos.x.wrapping_sub(401), tile_pos.y.wrapping_add(73)) * 3.0) as u32;
    (first_fruit, regrowth)
}

impl BerryBush {
    fn sprite_index(&self, current_day: u32) -> usize {
        if self.has_fruit {
            return 5;
        }

        match current_day
            .saturating_sub(self.planted_on_day)
            .saturating_add(self.starting_age_days)
        {
            0..=2 => 0,
            3..=4 => 1,
            5..=7 => 2,
            8..=9 => 3,
            _ => 4,
        }
    }
}

fn update_berry_bush_growth(
    day_cycle: Res<DayCycle>,
    asset_server: Res<AssetServer>,
    mut bushes: Query<(&mut BerryBush, &mut Sprite), With<SimulationActive>>,
) {
    for (mut bush, mut sprite) in &mut bushes {
        if !bush.has_fruit && day_cycle.day >= bush.next_harvest_day {
            bush.has_fruit = true;
        }

        let sprite_index = bush.sprite_index(day_cycle.day);
        if sprite_index != bush.displayed_sprite {
            sprite.image = asset_server.load(BERRY_BUSH_SPRITES[sprite_index]);
            bush.displayed_sprite = sprite_index;
        }
    }
}

fn harvest_berry_bushes(
    mut events: MessageReader<TriggerInteractionEvent>,
    day_cycle: Res<DayCycle>,
    asset_server: Res<AssetServer>,
    mut notification: ResMut<ActionNotification>,
    mut bushes: Query<(&mut BerryBush, &TilePos, &mut Sprite), With<SimulationActive>>,
    transforms: Query<&Transform>,
    mut commands: Commands,
) {
    for event in events.read() {
        let Ok((mut bush, _, mut sprite)) = bushes.get_mut(event.entity) else {
            continue;
        };

        if !bush.has_fruit {
            let days_remaining = bush.next_harvest_day.saturating_sub(day_cycle.day);
            notification.notify(format!("Berry bush is growing ({days_remaining} day(s) to fruit)."));
            continue;
        }

        let Ok(transform) = transforms.get(event.entity) else {
            continue;
        };
        spawn_ground_item(
            &mut commands,
            &asset_server,
            ItemType::Berry,
            BERRIES_PER_HARVEST,
            transform.translation.xy(),
            0.0,
        );
        bush.has_fruit = false;
        bush.next_harvest_day = day_cycle.day.saturating_add(bush.regrowth_days);
        sprite.image = asset_server.load(BERRY_BUSH_SPRITES[4]);
        bush.displayed_sprite = 4;
        notification.notify(format!("Harvested {BERRIES_PER_HARVEST} berries! Regrows in {} day(s).", bush.regrowth_days));
    }
}

fn update_torch_flicker(
    time: Res<Time>,
    mut torches: Query<(&mut Torch, &Children), With<SimulationActive>>,
    mut lights: Query<&mut PointLight2d, With<TorchLight>>,
) {
    for (mut torch, children) in &mut torches {
        let mut light_entity = None;
        for child in children.iter() {
            if lights.get(child).is_ok() {
                light_entity = Some(child);
                break;
            }
        }

        let Some(light_entity) = light_entity else {
            continue;
        };

        let Ok(mut light) = lights.get_mut(light_entity) else {
            continue;
        };

        if !torch.lit {
            light.intensity = 0.0;
            continue;
        }

        let flicker = 0.72 + (time.elapsed_secs() * 2.0 + torch.flicker_phase).sin() * 0.28;
        light.intensity = 3.0 * flicker.max(0.2);
    }
}

// --- INTERACTION MESSAGES ---

#[derive(Message)]
pub struct TriggerInteractionEvent {
    pub entity: Entity,
    pub interactor: Entity,
}

// --- CORE DISPATCHER SYSTEM ---

fn handle_interaction_input(
    keys: Res<ButtonInput<KeyCode>>,
    player_q: Query<(Entity, &Transform), With<Player>>,
    interactables: Query<(Entity, &TilePos, &Interactable), With<SimulationActive>>,
    mut ev_writer: MessageWriter<TriggerInteractionEvent>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let Ok((player_entity, player_pos)) = player_q.single() else {
        return;
    };

    for (entity, target_pos, interactable) in &interactables {
        let max_dist_sq = (interactable.interaction_range * interactable.interaction_range) as i32;
        let player_tile_position = world_to_int_tile(player_pos.translation.xy());
        if player_tile_position.distance_squared(target_pos.0) <= max_dist_sq {
            ev_writer.write(TriggerInteractionEvent {
                entity,
                interactor: player_entity,
            });
            break;
        }
    }
}

// --- SPECIFIC TILE ENTITY HANDLERS ---

pub fn toggle_torches(
    mut events: MessageReader<TriggerInteractionEvent>,
    mut torches: Query<(&mut Torch, &mut Sprite, &Children), With<SimulationActive>>,
    mut lights: Query<&mut PointLight2d, With<TorchLight>>,
    asset_server: Res<AssetServer>,
    mut notification: ResMut<crate::inventory::ActionNotification>,
) {
    for ev in events.read() {
        if let Ok((mut torch, mut sprite, children)) = torches.get_mut(ev.entity) {
            torch.lit = !torch.lit;
            let (sprite_image, light_intensity) = if torch.lit {
                notification.notify("Lit Torch ('E' to toggle)");
                (
                    asset_server.load("textures/torch/torch.png"),
                    3.0
                )
            } else {
                notification.notify("Extinguished Torch ('E' to toggle)");
                (
                    asset_server.load("textures/torch/torch_unlit.png"),
                    0.0
                )
            };

            sprite.image = sprite_image;

            for child in children {
                if let Ok(mut light) = lights.get_mut(*child) {
                    light.intensity = light_intensity;
                }
            }
        }
    }
}

#[derive(Bundle)]
pub struct TorchBundle {
    pub torch: Torch,
    pub simulation: SimulationTileEntity,
    pub interactable: Interactable,
    pub tile_pos: TilePos,
    pub transform: Transform,
    pub visibility: Visibility,
    pub sprite: Sprite,
    pub anchor: Anchor,
    pub shadow: Shadow,
}

impl TorchBundle {
    pub fn new(tile_pos: IVec2, lit: bool, asset_server: &AssetServer) -> Self {
        let world_pos = tile_pos.as_vec2() * 16.0 + Vec2::splat(8.0);

        Self {
            torch: Torch {
                lit,
                flicker_phase: rand::random::<f32>() * std::f32::consts::TAU,
            },
            simulation: SimulationTileEntity,
            interactable: Interactable { interaction_range: 1.5 },
            tile_pos: TilePos(tile_pos),
            transform: Transform::from_translation(world_pos.extend(y_sort_z(world_pos))),
            visibility: Visibility::Hidden,
            sprite: Sprite {
                image: if lit {
                    asset_server.load("textures/torch/torch.png")
                } else {
                    asset_server.load("textures/torch/torch_unlit.png")
                },
                ..default()
            },
            anchor: Anchor(Vec2 { x: 0.0, y: -0.35 }),
            shadow: Shadow(Vec2::new(0.0, 2.0)),
        }
    }
}

pub fn spawn_torch(commands: &mut Commands, tile_pos: IVec2, lit: bool, asset_server: &AssetServer) -> Entity {
    let torch_entity = commands.spawn(TorchBundle::new(tile_pos, lit, asset_server)).id();
    commands.entity(torch_entity).with_children(|parent| {
        parent.spawn((
            TorchLight,
            PointLight2d {
                intensity: if lit { 3.0 } else { 0.0 },
                radius: 620.0,
                falloff: 700.5,
                cast_shadows: true,
                color: Color::srgb(0.8, 0.55, 0.2),
                ..default()
            },
            Transform::from_translation(Vec3::new(0.0, 16.0, 0.0)),
            Visibility::Inherited,
        ));
    });
    torch_entity
}

/// Plants a new berry bush. It starts in stage 1 and first bears fruit after
/// a stable, per-tile 9–11 in-game-day growth period.
pub fn spawn_berry_bush(
    commands: &mut Commands,
    tile_pos: IVec2,
    planted_on_day: u32,
    asset_server: &AssetServer,
) -> Entity {
    spawn_berry_bush_with_age(commands, tile_pos, planted_on_day, 0, asset_server)
}

/// Spawns a naturally occurring bush with a varied, already-in-progress age.
pub fn spawn_wild_berry_bush(
    commands: &mut Commands,
    tile_pos: IVec2,
    current_day: u32,
    asset_server: &AssetServer,
) -> Entity {
    let age = (white_noise_2d(tile_pos.x.wrapping_sub(173), tile_pos.y.wrapping_add(307)) * 14.0) as u32;
    spawn_berry_bush_with_age(
        commands,
        tile_pos,
        current_day,
        age,
        asset_server,
    )
}

fn spawn_berry_bush_with_age(
    commands: &mut Commands,
    tile_pos: IVec2,
    planted_on_day: u32,
    age: u32,
    asset_server: &AssetServer,
) -> Entity {
    let world_pos = tile_pos.as_vec2() * 16.0 + Vec2::splat(8.0);
    let (first_fruit_days, regrowth_days) = berry_growth_days(tile_pos);
    let has_fruit = age >= first_fruit_days;
    let displayed_sprite = if has_fruit {
        5
    } else {
        match age {
            0..=2 => 0,
            3..=4 => 1,
            5..=7 => 2,
            8..=9 => 3,
            _ => 4,
        }
    };
    commands.spawn((
        BerryBush {
            planted_on_day,
            starting_age_days: age,
            next_harvest_day: planted_on_day.saturating_add(first_fruit_days.saturating_sub(age)),
            regrowth_days,
            has_fruit,
            displayed_sprite,
        },
        SimulationTileEntity,
        TilePos(tile_pos),
        Interactable { interaction_range: 1.5 },
        Transform::from_translation(world_pos.extend(y_sort_z(world_pos))),
        Visibility::Hidden,
        Sprite { image: asset_server.load(BERRY_BUSH_SPRITES[displayed_sprite]), ..default() },
        Anchor::BOTTOM_CENTER,
        Shadow(Vec2::new(0.0, 2.0)),
    )).id()
}

fn setup_demo_tile_entities(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {
    spawn_torch(&mut commands, IVec2::new(3, 3), true, &asset_server);
    spawn_torch(&mut commands, IVec2::new(5, 3), false, &asset_server);
}
