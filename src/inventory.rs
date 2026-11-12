use bevy::{prelude::*, sprite::Anchor};

use crate::{
    graphics::{animations::FacingDirection, shadow::{IndependentShadow, Shadow, ShadowFor}},
    player::{AttackCooldown, Health, Player},
    tile_entities::{TilePos, Torch, spawn_berry_bush, spawn_torch},
    world_generation::{PhysicalWorld, TileType},
    daycycle::DayCycle,
    world_control::world_to_int_tile,
    world_rendering::YSort,
};

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app
            .init_resource::<ActionNotification>()
            .add_message::<AttackEvent>()
            .add_message::<EatEvent>()
            .add_systems(Startup, setup_starting_inventory.after(crate::player::spawn_player))
            .add_systems(Update, (
                tick_ground_item_cooldowns,
                animate_ground_items,
                pickup_nearby_items,
                cleanup_orphaned_ground_item_shadows,
                slash_effect_lifecycle,
                update_action_notification,
            ))
            .add_systems(Update, (handle_berry_seed_planting, handle_item_abilities)
                .run_if(crate::world_generation::world_is_ready));
    }
}

// ---------------------------------------------------------------------------
// Item Definitions & Metadata
// ---------------------------------------------------------------------------

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ItemType {
    Sword,
    Apple,
    Berry,
    BerrySeed,
    Potion,
    Stone,
    Fiber,
    Torch,
}

impl ItemType {
    pub fn name(&self) -> &'static str {
        match self {
            ItemType::Sword => "Iron Sword",
            ItemType::Apple => "Red Apple",
            ItemType::Berry => "Wild Berry",
            ItemType::BerrySeed => "Berry Seed",
            ItemType::Potion => "Health Potion",
            ItemType::Stone => "Stone",
            ItemType::Fiber => "Plant Fiber",
            ItemType::Torch => "Torch",
        }
    }

    pub fn max_stack(&self) -> usize {
        match self {
            ItemType::Sword => 1,
            ItemType::Apple => 16,
            ItemType::Berry => 32,
            ItemType::BerrySeed => 32,
            ItemType::Potion => 8,
            ItemType::Stone => 64,
            ItemType::Fiber => 99,
            ItemType::Torch => 16,
        }
    }

    pub fn icon_path(&self) -> &'static str {
        match self {
            ItemType::Sword => "textures/items/sword/sword.png",
            ItemType::Apple => "textures/items/apple/apple.png",
            ItemType::Berry => "textures/items/berry/berry.png",
            // Reuses the berry icon until dedicated seed art is available.
            ItemType::BerrySeed => "textures/items/berry/berry.png",
            ItemType::Potion => "textures/items/potion/potion.png",
            ItemType::Stone => "textures/stone/stone_0.png",
            ItemType::Fiber => "textures/pink_flower/red_flower.png",
            ItemType::Torch => "textures/torch/torch_unlit.png",
        }
    }
}

// ---------------------------------------------------------------------------
// Item Stack
// ---------------------------------------------------------------------------

#[derive(Component, Clone, Debug)]
pub struct ItemStack {
    pub kind: ItemType,
    pub count: usize,
    pub max: usize,
}

impl ItemStack {
    pub fn new(kind: ItemType, count: usize) -> Self {
        Self {
            kind,
            count,
            max: kind.max_stack(),
        }
    }

    /// Attempts to merge another stack into this one.
    /// Mutates both stacks and leaves any remainder in `other`.
    pub fn try_merge(&mut self, other: &mut ItemStack) {
        if self.kind != other.kind {
            return;
        }

        let available_space = self.max.saturating_sub(self.count);
        let transfer_amount = available_space.min(other.count);

        if transfer_amount != 0 {
            info!("Merged {} {:?} item(s)", transfer_amount, self.kind);
        }

        self.count += transfer_amount;
        other.count -= transfer_amount;
    }
}

// ---------------------------------------------------------------------------
// Item Abilities
// ---------------------------------------------------------------------------

#[derive(Component, Clone, Debug)]
pub struct AttackAbility {
    pub damage: f32,
    pub range: f32,
    pub cooldown: f32,
}

impl Default for AttackAbility {
    fn default() -> Self {
        Self {
            damage: 20.0,
            range: 42.0,
            cooldown: 0.35,
        }
    }
}

#[derive(Component, Clone, Debug)]
pub struct EatAbility {
    pub heal_amount: f32,
}

impl Default for EatAbility {
    fn default() -> Self {
        Self {
            heal_amount: 20.0,
        }
    }
}

#[derive(Component, Clone, Debug, Default)]
pub struct PlaceAbility;

/// Marks a seed item that can be planted on a suitable terrain tile.
#[derive(Component, Clone, Debug, Default)]
pub struct PlantSeedAbility;

// ---------------------------------------------------------------------------
// Inventory Component
// ---------------------------------------------------------------------------

#[derive(Component, Clone, Debug)]
pub struct Inventory {
    pub items: Vec<Entity>,
    pub max_capacity: usize,
    pub selected_slot: usize,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            max_capacity: 10,
            selected_slot: 0,
        }
    }
}

impl Inventory {
    pub fn with_capacity(mut self, capacity: usize) -> Self {
        self.max_capacity = capacity;
        self
    }

    pub fn selected_item(&self) -> Option<Entity> {
        self.items.get(self.selected_slot).copied()
    }

    pub fn cycle_slot(&mut self, delta: i32) {
        if self.items.is_empty() {
            self.selected_slot = 0;
            return;
        }
        let cap = self.items.len() as i32;
        let next = (self.selected_slot as i32).saturating_add(delta).clamp(0, cap - 1);
        self.selected_slot = next as usize;
    }

    pub fn add_item(&mut self, entity: Entity) -> bool {
        if self.items.len() < self.max_capacity {
            self.items.push(entity);
            true
        } else {
            false
        }
    }

    pub fn remove_item(&mut self, entity: Entity) -> bool {
        if let Some(pos) = self.items.iter().position(|&e| e == entity) {
            self.items.remove(pos);
            if self.selected_slot >= self.items.len() && self.selected_slot > 0 {
                self.selected_slot = self.items.len().saturating_sub(1);
            }
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Physical Ground Items & Effects
// ---------------------------------------------------------------------------

// Let newly spawned loot remain visible before it can be automatically picked up.
const INITIAL_PICKUP_DELAY_SECS: f32 = 0.8;

#[derive(Component, Clone, Debug)]
pub struct GroundItem {
    pub pickup_delay: Timer,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct GroundItemPresentation {
    base_y: f32,
    phase: f32,
}

impl Default for GroundItem {
    fn default() -> Self {
        Self::with_delay(INITIAL_PICKUP_DELAY_SECS)
    }
}

impl GroundItem {
    pub fn with_delay(seconds: f32) -> Self {
        Self {
            pickup_delay: Timer::from_seconds(
                seconds.max(INITIAL_PICKUP_DELAY_SECS),
                TimerMode::Once,
            ),
        }
    }
}

pub const PICKUP_RADIUS: f32 = 32.0;

#[derive(Component)]
pub struct SlashEffect {
    pub timer: Timer,
}

// ---------------------------------------------------------------------------
// Notifications & Events
// ---------------------------------------------------------------------------

#[derive(Resource)]
pub struct ActionNotification {
    pub message: String,
    pub timer: Timer,
}

impl Default for ActionNotification {
    fn default() -> Self {
        Self {
            message: "Welcome! Press 1-9 to select items, LMB to use, Q to drop, E to interact, I for inventory.".to_string(),
            timer: Timer::from_seconds(6.0, TimerMode::Once),
        }
    }
}

impl ActionNotification {
    pub fn notify(&mut self, text: impl Into<String>) {
        self.message = text.into();
        self.timer = Timer::from_seconds(3.5, TimerMode::Once);
    }
}

#[derive(Message, Clone, Debug)]
pub struct AttackEvent {
    pub attacker: Entity,
    pub item_entity: Entity,
    pub origin: Vec2,
    pub direction: Vec2,
    pub damage: f32,
    pub range: f32,
}

#[derive(Message, Clone, Debug)]
pub struct EatEvent {
    pub consumer: Entity,
    pub item_entity: Entity,
    pub heal_amount: f32,
}

// ---------------------------------------------------------------------------
// Spawning Helpers
// ---------------------------------------------------------------------------

/// Spawns a purely logical item entity suitable for holding inside an Inventory.
pub fn spawn_inventory_item(
    commands: &mut Commands,
    kind: ItemType,
    count: usize,
) -> Entity {
    let mut entity_cmds = commands.spawn(ItemStack::new(kind, count));

    match kind {
        ItemType::Sword => {
            entity_cmds.insert(AttackAbility {
                damage: 20.0,
                range: 45.0,
                cooldown: 0.35,
            });
        }
        ItemType::Apple => {
            entity_cmds.insert(EatAbility { heal_amount: 20.0 });
        }
        ItemType::Berry => {
            entity_cmds.insert(EatAbility { heal_amount: 10.0 });
        }
        ItemType::BerrySeed => {
            entity_cmds.insert(PlantSeedAbility);
        }
        ItemType::Potion => {
            entity_cmds.insert(EatAbility { heal_amount: 50.0 });
        }
        ItemType::Torch => {
            entity_cmds.insert(PlaceAbility);
        }
        ItemType::Stone => {
            entity_cmds.insert(AttackAbility {
                damage: 5.0,
                range: 28.0,
                cooldown: 0.5,
            });
        }
        _ => {}
    }

    entity_cmds.id()
}

/// Spawns ground loot with an initial pickup cooldown. `delay_secs` can extend it.
pub fn spawn_ground_item(
    commands: &mut Commands,
    asset_server: &AssetServer,
    kind: ItemType,
    count: usize,
    pos: Vec2,
    delay_secs: f32,
) -> Entity {
    let item_entity = spawn_inventory_item(commands, kind, count);

    commands.entity(item_entity).insert((
        Sprite {
            image: asset_server.load(kind.icon_path()),
            ..default()
        },
        Anchor::BOTTOM_CENTER,        
        GroundItem::with_delay(delay_secs),
        GroundItemPresentation {
            base_y: pos.y,
            // Avoid every pickup moving in lockstep.
            phase: pos.x * 0.31 + pos.y * 0.17,
        },
        Transform::from_xyz(pos.x, pos.y, 0.0),
        Visibility::default(),
        Shadow(Vec2::new(0., 4.)),
        IndependentShadow,
    ));

    item_entity
}

// ---------------------------------------------------------------------------
// Startup Systems
// ---------------------------------------------------------------------------

pub fn setup_starting_inventory(
    mut commands: Commands,
    mut player_query: Query<&mut Inventory, With<Player>>,
) {
    let Ok(mut inventory) = player_query.single_mut() else {
        return;
    };

    let sword = spawn_inventory_item(&mut commands, ItemType::Sword, 1);
    inventory.add_item(sword);
}

// ---------------------------------------------------------------------------
// Update Systems
// ---------------------------------------------------------------------------

pub fn tick_ground_item_cooldowns(
    time: Res<Time>,
    mut ground_items: Query<&mut GroundItem>,
) {
    for mut ground in &mut ground_items {
        ground.pickup_delay.tick(time.delta());
    }
}

/// Gives pickups a visual cue while their independent shadows remain still.
pub fn animate_ground_items(
    time: Res<Time>,
    mut ground_items: Query<(&mut Transform, &GroundItemPresentation), With<GroundItem>>,
) {
    for (mut transform, presentation) in &mut ground_items {
        let wave = (time.elapsed_secs() * 3.0 + presentation.phase).sin();
        transform.translation.y = presentation.base_y + wave * 1.25;

        let squash = wave * 0.035;
        transform.scale = Vec3::new(1.0 + squash, 1.0 - squash, 1.0);
    }
}

pub fn pickup_nearby_items(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut notification: ResMut<ActionNotification>,
    mut inventories: Query<(&Transform, &mut Inventory)>,
    mut ground_items: Query<(Entity, &Transform, &mut ItemStack, &GroundItem)>,
    mut inventory_stacks: Query<&mut ItemStack, Without<GroundItem>>,
    shadows: Query<(Entity, &ShadowFor)>,
) {
    for (inv_transform, mut inventory) in inventories.iter_mut() {
        let inv_pos = inv_transform.translation;

        for (ground_entity, ground_transform, mut ground_stack, ground_item) in ground_items.iter_mut() {
            if ground_stack.count == 0 {
                continue;
            }

            // Respect pickup cooldown for recently dropped/broken items
            if !ground_item.pickup_delay.is_finished() {
                continue;
            }

            if ground_transform.translation.distance(inv_pos) > PICKUP_RADIUS {
                continue;
            }

            let initial_count = ground_stack.count;
            let kind = ground_stack.kind;

            // Attempt to merge into existing incomplete stacks
            for &inv_item_entity in &inventory.items {
                if let Ok(mut inv_stack) = inventory_stacks.get_mut(inv_item_entity) {
                    inv_stack.try_merge(&mut ground_stack);
                }
                if ground_stack.count == 0 {
                    break;
                }
            }

            let absorbed = initial_count - ground_stack.count;
            if absorbed > 0 {
                notification.notify(format!("Picked up {}x {}", absorbed, kind.name()));
                commands.spawn((
                    AudioPlayer::new(asset_server.load("sounds/item_pickup.wav")),
                    PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.6)),
                ));
            }

            // If remainder and room available, add as a new item in inventory
            if ground_stack.count > 0 && inventory.items.len() < inventory.max_capacity {
                let picked_up_count = ground_stack.count;
                inventory.items.push(ground_entity);

                notification.notify(format!("Picked up {}x {}", picked_up_count, kind.name()));

                commands.spawn((
                    AudioPlayer::new(asset_server.load("sounds/item_pickup.wav")),
                    PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.6)),
                ));

                // Strip physical presence components
                despawn_ground_item_shadows(&mut commands, ground_entity, &shadows);
                commands.entity(ground_entity)
                    .remove::<GroundItem>()
                    .remove::<GroundItemPresentation>()
                    .remove::<Transform>()
                    .remove::<GlobalTransform>()
                    .remove::<Sprite>()
                    .remove::<Shadow>()
                    .remove::<IndependentShadow>();
            } else if ground_stack.count == 0 {
                despawn_ground_item_shadows(&mut commands, ground_entity, &shadows);
                commands.entity(ground_entity).despawn();
            }
        }
    }
}

fn despawn_ground_item_shadows(
    commands: &mut Commands,
    owner: Entity,
    shadows: &Query<(Entity, &ShadowFor)>,
) {
    for (shadow_entity, shadow_for) in shadows.iter() {
        if shadow_for.0 == owner {
            commands.entity(shadow_entity).despawn();
        }
    }
}

/// Covers the frame where an item and its shadow are created or removed by
/// different systems.
pub fn cleanup_orphaned_ground_item_shadows(
    mut commands: Commands,
    ground_items: Query<(), With<GroundItem>>,
    shadows: Query<(Entity, &ShadowFor)>,
) {
    for (shadow_entity, shadow_for) in &shadows {
        if ground_items.get(shadow_for.0).is_err() {
            commands.entity(shadow_entity).despawn();
        }
    }
}

pub fn handle_item_abilities(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut notification: ResMut<ActionNotification>,
    mut attack_writer: MessageWriter<AttackEvent>,
    mut eat_writer: MessageWriter<EatEvent>,
    mut player_q: Query<(Entity, &Transform, &FacingDirection, &mut Health, &mut AttackCooldown, &mut Inventory), With<Player>>,
    mut item_stacks: Query<&mut ItemStack>,
    attack_abilities: Query<&AttackAbility>,
    eat_abilities: Query<&EatAbility>,
    place_abilities: Query<&PlaceAbility>,
    mut damageable_entities: Query<(Entity, &Transform, &mut Health), Without<Player>>,
    placed_torches: Query<(Entity, &Transform, &TilePos), With<Torch>>,
) {
    let Ok((player_entity, player_transform, facing, mut player_health, mut attack_cd, mut inventory)) = player_q.single_mut() else {
        return;
    };

    attack_cd.0.tick(time.delta());

    // Debug damage key: Press H to hurt player so user can test eating food
    if keys.just_pressed(KeyCode::KeyH) {
        player_health.take_damage(15.0);
        notification.notify(format!("Took 15 damage! [HP: {:.0}/{:.0}]", player_health.current, player_health.max));
    }

    let Some(selected_item_entity) = inventory.selected_item() else {
        return;
    };

    // Drop item: Press Q (adds 1.5s pickup delay so it isn't instantly picked back up)
    if keys.just_pressed(KeyCode::KeyQ) {
        if let Ok(mut stack) = item_stacks.get_mut(selected_item_entity) {
            let drop_kind = stack.kind;
            let dir = facing.as_vec2();
            let drop_pos = player_transform.translation.xy() + dir * 20.0;

            if stack.count > 1 {
                stack.count -= 1;
                spawn_ground_item(&mut commands, &asset_server, drop_kind, 1, drop_pos, 1.5);
            } else {
                inventory.remove_item(selected_item_entity);
                commands.entity(selected_item_entity).despawn();
                spawn_ground_item(&mut commands, &asset_server, drop_kind, 1, drop_pos, 1.5);
            }

            notification.notify(format!("Dropped 1x {} (cooling down before pickup)", drop_kind.name()));
        }
        return;
    }

    let has_attack = attack_abilities.get(selected_item_entity).ok();
    let has_eat = eat_abilities.get(selected_item_entity).ok();
    let has_place = place_abilities.get(selected_item_entity).ok();

    let lmb_pressed = mouse_buttons.just_pressed(MouseButton::Left) || keys.just_pressed(KeyCode::Space);
    let rmb_pressed = mouse_buttons.just_pressed(MouseButton::Right);

    // Primary Ability execution (LMB / Space)
    if lmb_pressed {
        if let Some(att) = has_attack {
            // Execute Attack
            if attack_cd.0.is_finished() {
                attack_cd.0 = Timer::from_seconds(att.cooldown, TimerMode::Once);

                let dir = facing.as_vec2();
                let slash_pos = player_transform.translation.xy() + dir * 18.0;
                let angle = dir.y.atan2(dir.x);

                // Spawn visual slash arc effect
                commands.spawn((
                    Sprite {
                        image: asset_server.load("textures/items/sword/slash.png"),
                        ..default()
                    },
                    Transform {
                        translation: slash_pos.extend(player_transform.translation.z + 1.0),
                        rotation: Quat::from_rotation_z(angle),
                        scale: Vec3::splat(1.0),
                    },
                    YSort,
                    SlashEffect {
                        timer: Timer::from_seconds(0.12, TimerMode::Once),
                    },
                ));

                // Audio feedback
                commands.spawn((
                    AudioPlayer::new(asset_server.load("sounds/item_pickup.wav")),
                    PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.5)),
                ));

                // 1. Damage damageable creatures/targets within range
                let mut hits = 0;
                for (_target_entity, target_transform, mut target_hp) in &mut damageable_entities {
                    let diff = target_transform.translation.xy() - player_transform.translation.xy();
                    if diff.length() <= att.range && diff.normalize_or_zero().dot(dir) > 0.25 {
                        target_hp.take_damage(att.damage);
                        hits += 1;
                    }
                }

                if let Ok(stack) = item_stacks.get(selected_item_entity) {
                    if hits > 0 {
                        notification.notify(format!("Hit {} target(s) with {}! ({:.0} dmg)", hits, stack.kind.name(), att.damage));
                    } else {
                        notification.notify(format!("Swung {}! ({:.0} dmg)", stack.kind.name(), att.damage));
                    }
                }

                attack_writer.write(AttackEvent {
                    attacker: player_entity,
                    item_entity: selected_item_entity,
                    origin: player_transform.translation.xy(),
                    direction: dir,
                    damage: att.damage,
                    range: att.range,
                });
            }
            return;
        } else if let Some(eat) = has_eat {
            // Food item: primary action eats it
            trigger_eat(
                &mut commands,
                &asset_server,
                &mut notification,
                &mut eat_writer,
                &mut player_health,
                &mut inventory,
                selected_item_entity,
                eat.heal_amount,
                player_entity,
                &mut item_stacks,
            );
            return;
        } else if has_place.is_some() {
            // Torch / placeable item: primary action places it in the world
            trigger_place_torch(
                &mut commands,
                &asset_server,
                &mut notification,
                &mut inventory,
                selected_item_entity,
                player_transform.translation.xy(),
                facing,
                &mut item_stacks,
                &placed_torches,
            );
            return;
        }
    }

    // Secondary Ability execution (RMB)
    if rmb_pressed {
        if let Some(eat) = has_eat {
            trigger_eat(
                &mut commands,
                &asset_server,
                &mut notification,
                &mut eat_writer,
                &mut player_health,
                &mut inventory,
                selected_item_entity,
                eat.heal_amount,
                player_entity,
                &mut item_stacks,
            );
        } else if has_place.is_some() {
            trigger_place_torch(
                &mut commands,
                &asset_server,
                &mut notification,
                &mut inventory,
                selected_item_entity,
                player_transform.translation.xy(),
                facing,
                &mut item_stacks,
                &placed_torches,
            );
        }
    }
}

fn handle_berry_seed_planting(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut notification: ResMut<ActionNotification>,
    mut player_q: Query<(&Transform, &FacingDirection, &mut Inventory), With<Player>>,
    mut item_stacks: Query<&mut ItemStack>,
    plant_seed_abilities: Query<&PlantSeedAbility>,
    placed_torches: Query<(Entity, &Transform, &TilePos), With<Torch>>,
    berry_bushes: Query<&TilePos, With<crate::tile_entities::BerryBush>>,
    world: Res<PhysicalWorld>,
    day_cycle: Res<DayCycle>,
) {
    let pressed = mouse_buttons.just_pressed(MouseButton::Left)
        || mouse_buttons.just_pressed(MouseButton::Right)
        || keys.just_pressed(KeyCode::Space);
    if !pressed {
        return;
    }

    let Ok((player_transform, facing, mut inventory)) = player_q.single_mut() else {
        return;
    };
    let Some(item_entity) = inventory.selected_item() else {
        return;
    };
    if plant_seed_abilities.get(item_entity).is_err() {
        return;
    }

    trigger_plant_berry_seed(
        &mut commands,
        &asset_server,
        &mut notification,
        &mut inventory,
        item_entity,
        player_transform.translation.xy(),
        facing,
        &mut item_stacks,
        &placed_torches,
        &berry_bushes,
        &world,
        day_cycle.day,
    );
}

#[allow(clippy::too_many_arguments)]
fn trigger_plant_berry_seed(
    commands: &mut Commands,
    asset_server: &AssetServer,
    notification: &mut ActionNotification,
    inventory: &mut Inventory,
    item_entity: Entity,
    player_pos: Vec2,
    facing: &FacingDirection,
    item_stacks: &mut Query<&mut ItemStack>,
    placed_torches: &Query<(Entity, &Transform, &TilePos), With<Torch>>,
    berry_bushes: &Query<&TilePos, With<crate::tile_entities::BerryBush>>,
    world: &PhysicalWorld,
    current_day: u32,
) {
    let target_tile = world_to_int_tile(player_pos) + facing.as_ivec2();

    if !matches!(world.get_tile(target_tile), Some(TileType::Grass | TileType::LushGrass | TileType::TundraGrass | TileType::DryGrass | TileType::Dirt)) {
        notification.notify("Berry seeds need grass or dirt.");
        return;
    }
    if world.get_foliage(target_tile).is_some()
        || placed_torches.iter().any(|(_, _, tile)| tile.0 == target_tile)
        || berry_bushes.iter().any(|tile| tile.0 == target_tile)
    {
        notification.notify("That tile is already occupied.");
        return;
    }

    spawn_berry_bush(commands, target_tile, current_day, asset_server);

    if let Ok(mut stack) = item_stacks.get_mut(item_entity) {
        stack.count -= 1;
        if stack.count == 0 {
            inventory.remove_item(item_entity);
            commands.entity(item_entity).despawn();
        }
    }
    notification.notify("Planted a berry seed. First harvest: day 10.");
}

fn trigger_place_torch(
    commands: &mut Commands,
    asset_server: &AssetServer,
    notification: &mut ActionNotification,
    inventory: &mut Inventory,
    item_entity: Entity,
    player_pos: Vec2,
    facing: &FacingDirection,
    item_stacks: &mut Query<&mut ItemStack>,
    placed_torches: &Query<(Entity, &Transform, &TilePos), With<Torch>>,
) {
    let player_tile = world_to_int_tile(player_pos);
    let offset = facing.as_ivec2();
    let target_tile = player_tile + offset;

    // Don't place on top of an existing torch
    if placed_torches.iter().any(|(_, _, tile)| tile.0 == target_tile) {
        notification.notify("A torch is already placed there!");
        return;
    }

    // Spawn the placed torch in the world (starts lit)
    spawn_torch(commands, target_tile, true, asset_server);

    // Decrement item stack in inventory
    if let Ok(mut stack) = item_stacks.get_mut(item_entity) {
        stack.count -= 1;
        if stack.count == 0 {
            inventory.remove_item(item_entity);
            commands.entity(item_entity).despawn();
        }
    }

    commands.spawn((
        AudioPlayer::new(asset_server.load("sounds/item_pickup.wav")),
        PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.8)),
    ));

    notification.notify("Placed Torch! ('E' to toggle)");
}

fn trigger_eat(
    commands: &mut Commands,
    asset_server: &AssetServer,
    notification: &mut ActionNotification,
    eat_writer: &mut MessageWriter<EatEvent>,
    player_health: &mut Health,
    inventory: &mut Inventory,
    item_entity: Entity,
    heal_amount: f32,
    player_entity: Entity,
    item_stacks: &mut Query<&mut ItemStack>,
) {
    if player_health.current >= player_health.max {
        notification.notify("HP is already full!");
        return;
    }

    let Ok(mut stack) = item_stacks.get_mut(item_entity) else {
        return;
    };

    let kind = stack.kind;
    player_health.heal(heal_amount);
    stack.count -= 1;

    if stack.count == 0 {
        inventory.remove_item(item_entity);
        commands.entity(item_entity).despawn();
    }

    commands.spawn((
        AudioPlayer::new(asset_server.load("sounds/item_pickup.wav")),
        PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(1.0)),
    ));

    eat_writer.write(EatEvent {
        consumer: player_entity,
        item_entity,
        heal_amount,
    });

    notification.notify(format!(
        "Ate {}! (+{:.0} HP) [HP: {:.0}/{:.0}]",
        kind.name(),
        heal_amount,
        player_health.current,
        player_health.max
    ));
}

pub fn slash_effect_lifecycle(
    mut commands: Commands,
    time: Res<Time>,
    mut query: Query<(Entity, &mut SlashEffect)>,
) {
    for (entity, mut effect) in &mut query {
        effect.timer.tick(time.delta());
        if effect.timer.is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

pub fn update_action_notification(
    time: Res<Time>,
    mut notification: ResMut<ActionNotification>,
) {
    notification.timer.tick(time.delta());
}
