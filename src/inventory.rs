use bevy::{prelude::*, sprite::Anchor};

use crate::{
    graphics::{animations::FacingDirection, shadow::{IndependentShadow, Shadow, ShadowFor}},
    player::{AttackCooldown, Health, Player},
    tile_entities::{TilePos, Torch, spawn_torch},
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
            .add_systems(Startup, (
                spawn_starting_ground_items,
                setup_starting_inventory.after(crate::player::spawn_player),
            ))
            .add_systems(Update, (
                tick_ground_item_cooldowns,
                animate_ground_items,
                pickup_nearby_items,
                cleanup_orphaned_ground_item_shadows,
                handle_item_abilities,
                slash_effect_lifecycle,
                update_action_notification,
            ));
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
            ItemType::Potion => "Health Potion",
            ItemType::Stone => "Stone",
            ItemType::Fiber => "Plant Fiber",
            ItemType::Torch => "Torch",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            ItemType::Sword => "A sharp iron blade for cutting down foes and breaking placed torches.",
            ItemType::Apple => "A crisp, juicy apple. Restores 20 HP.",
            ItemType::Berry => "Sweet and tart wild berries. Restores 10 HP.",
            ItemType::Potion => "A flask of red healing liquid. Restores 50 HP.",
            ItemType::Stone => "A sturdy rock. Can be thrown or used as a bludgeon.",
            ItemType::Fiber => "Useful crafting material gathered from plants.",
            ItemType::Torch => "Can be placed in the world. Unlit in inventory. Press 'E' to toggle when placed.",
        }
    }

    pub fn max_stack(&self) -> usize {
        match self {
            ItemType::Sword => 1,
            ItemType::Apple => 16,
            ItemType::Berry => 32,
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

pub fn format_abilities(
    attack: Option<&AttackAbility>,
    eat: Option<&EatAbility>,
    place: Option<&PlaceAbility>,
) -> String {
    let mut parts = Vec::new();
    if let Some(att) = attack {
        parts.push(format!("[LMB] Attack ({:.0} dmg, {:.2}s cd)", att.damage, att.cooldown));
    }
    if let Some(e) = eat {
        parts.push(format!("[LMB/RMB] Eat (+{:.0} HP)", e.heal_amount));
    }
    if place.is_some() {
        parts.push("[LMB] Place in World".to_string());
    }
    if parts.is_empty() {
        "None (Resource)".to_string()
    } else {
        parts.join("  •  ")
    }
}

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

    pub fn select_slot(&mut self, slot: usize) {
        if slot < self.max_capacity {
            self.selected_slot = slot;
        }
    }

    pub fn cycle_slot(&mut self, delta: i32) {
        if self.max_capacity == 0 {
            return;
        }
        let cap = self.max_capacity as i32;
        let next = (self.selected_slot as i32 + delta).rem_euclid(cap);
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
        Self {
            pickup_delay: Timer::from_seconds(0.0, TimerMode::Once),
        }
    }
}

impl GroundItem {
    pub fn with_delay(seconds: f32) -> Self {
        Self {
            pickup_delay: Timer::from_seconds(seconds, TimerMode::Once),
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

/// Spawns an item on the ground in the world with an optional pickup cooldown.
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

    let apple = spawn_inventory_item(&mut commands, ItemType::Apple, 5);
    inventory.add_item(apple);

    let potion = spawn_inventory_item(&mut commands, ItemType::Potion, 2);
    inventory.add_item(potion);

    let torch = spawn_inventory_item(&mut commands, ItemType::Torch, 3);
    inventory.add_item(torch);

    let stone = spawn_inventory_item(&mut commands, ItemType::Stone, 12);
    inventory.add_item(stone);
}

pub fn spawn_starting_ground_items(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {
    // Starting sword in the world (as previously located)
    spawn_ground_item(&mut commands, &asset_server, ItemType::Sword, 1, Vec2::new(59.5, 39.5), 0.0);

    // Ground items nearby to test pickup and stack merging
    spawn_ground_item(&mut commands, &asset_server, ItemType::Apple, 3, Vec2::new(-35.0, 25.0), 0.0);
    spawn_ground_item(&mut commands, &asset_server, ItemType::Berry, 6, Vec2::new(35.0, -25.0), 0.0);
    spawn_ground_item(&mut commands, &asset_server, ItemType::Torch, 2, Vec2::new(15.0, 35.0), 0.0);
    spawn_ground_item(&mut commands, &asset_server, ItemType::Stone, 8, Vec2::new(-20.0, -35.0), 0.0);
    spawn_ground_item(&mut commands, &asset_server, ItemType::Fiber, 5, Vec2::new(45.0, 15.0), 0.0);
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

    // Slot selection via number keys 1-9 and 0
    if keys.just_pressed(KeyCode::Digit1) { inventory.select_slot(0); }
    if keys.just_pressed(KeyCode::Digit2) { inventory.select_slot(1); }
    if keys.just_pressed(KeyCode::Digit3) { inventory.select_slot(2); }
    if keys.just_pressed(KeyCode::Digit4) { inventory.select_slot(3); }
    if keys.just_pressed(KeyCode::Digit5) { inventory.select_slot(4); }
    if keys.just_pressed(KeyCode::Digit6) { inventory.select_slot(5); }
    if keys.just_pressed(KeyCode::Digit7) { inventory.select_slot(6); }
    if keys.just_pressed(KeyCode::Digit8) { inventory.select_slot(7); }
    if keys.just_pressed(KeyCode::Digit9) { inventory.select_slot(8); }
    if keys.just_pressed(KeyCode::Digit0) { inventory.select_slot(9); }
    if keys.just_pressed(KeyCode::ArrowRight) { inventory.cycle_slot(1); }
    if keys.just_pressed(KeyCode::ArrowLeft) { inventory.cycle_slot(-1); }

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
    let rmb_pressed = mouse_buttons.just_pressed(MouseButton::Right) || keys.just_pressed(KeyCode::KeyF);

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

                // 2. Destroy and drop placed/generated torches in range of the sword swing!
                let mut torches_destroyed = 0;
                for (torch_entity, torch_transform, _) in &placed_torches {
                    let torch_pos = torch_transform.translation.xy();
                    let diff = torch_pos - player_transform.translation.xy();
                    if diff.length() <= att.range && (diff.normalize_or_zero().dot(dir) > 0.15 || diff.length() < 22.0) {
                        commands.entity(torch_entity).despawn();
                        // Drop as a Torch GroundItem with a 0.8s pickup cooldown
                        spawn_ground_item(&mut commands, &asset_server, ItemType::Torch, 1, torch_pos, 0.8);
                        torches_destroyed += 1;
                    }
                }

                if let Ok(stack) = item_stacks.get(selected_item_entity) {
                    if torches_destroyed > 0 {
                        notification.notify(format!("Destroyed {} Torch(es)! Dropped torch item.", torches_destroyed));
                    } else if hits > 0 {
                        notification.notify(format!("Hit {} target(s) with {}! ({:.0} dmg)", hits, stack.kind.name(), att.damage));
                    } else {
                        notification.notify(format!("Swung {}! ({:.0} dmg)", stack.kind.name(), att.damage));
                    }
                }

                attack_writer.write(AttackEvent {
                    attacker: player_entity,
                    item_entity: selected_item_entity,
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

    // Secondary Ability execution (RMB / KeyF)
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

    notification.notify("Placed Torch! ('E' to toggle, attack with sword to break)");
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
