use bevy::prelude::*;

use crate::graphics::shadow::Shadow;

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app
        .add_systems(Startup, (
            spawn_starting_sword,
        ))
        .add_systems(Update, (
            pickup_nearby_items,
        ));
    }
}

// 1. Added basic derives to make the enum usable for comparisons.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemType {
    Fiber,
    Stone,
    Sword,
}

// 2. Added a helper method to handle the math of merging stacks.
#[derive(Component, Clone, Debug)]
pub struct ItemStack {
    pub kind: ItemType,
    pub count: usize,
    pub max: usize,
}

impl ItemStack {
    /// Attempts to merge another stack into this one.
    /// Mutates both stacks and leaves the remainder in `other`.
    pub fn try_merge(&mut self, other: &mut ItemStack) {
        if self.kind != other.kind {
            return;
        }
        
        let available_space = self.max.saturating_sub(self.count);
        let transfer_amount = available_space.min(other.count);

        if transfer_amount != 0 {
            info!("Moving {:?} item(s) from {:?} to {:?}", transfer_amount, other, self)
        }
        
        self.count += transfer_amount;
        other.count -= transfer_amount;
    }
}

#[derive(Component, Default)]
pub struct Inventory {
    pub items: Vec<Entity>,
    pub max_capacity: usize,
}
impl Inventory {
    pub fn with_capacity(self, capacity: usize) -> Self {
        Self { items: self.items, max_capacity: capacity }
    }
}

// items physically in the world 
#[derive(Component)]
pub struct GroundItem;

// Configuration constant for how close an entity needs to be to pick up items.
pub const PICKUP_RADIUS: f32 = 32.0;

pub fn pickup_nearby_items(
    mut commands: Commands,
    // We only need to check inventories that have a location (Transform)
    mut inventories: Query<(&Transform, &mut Inventory)>,
    
    // Query 1: Items currently on the ground
    mut ground_items: Query<(Entity, &Transform, &mut ItemStack), With<GroundItem>>,
    
    // Query 2: Items currently in an inventory. 
    // The `Without<GroundItem>` ensures Bevy knows these two queries don't overlap,
    // preventing mutable borrow panics.
    mut inventory_stacks: Query<&mut ItemStack, Without<GroundItem>>,
) {
    for (inv_transform, mut inventory) in inventories.iter_mut() {
        let inv_pos = inv_transform.translation;

        for (ground_entity, ground_transform, mut ground_stack) in ground_items.iter_mut() {
            // Skip if it was already picked up by another inventory in this exact frame
            if ground_stack.count == 0 {
                continue; 
            }

            // Distance check
            if ground_transform.translation.distance(inv_pos) > PICKUP_RADIUS {
                continue;
            }

            // Step A: Attempt to merge the ground item into existing incomplete stacks
            for &inv_item_entity in &inventory.items {
                if let Ok(mut inv_stack) = inventory_stacks.get_mut(inv_item_entity) {
                    inv_stack.try_merge(&mut ground_stack);
                }
                
                // If the ground item has been completely absorbed, stop checking.
                if ground_stack.count == 0 {
                    break; 
                }
            }

            // Step B: If there is still a remainder, add it as a new stack if there is room.
            if ground_stack.count > 0 && inventory.items.len() < inventory.max_capacity {
                inventory.items.push(ground_entity);
                
                info!("Picking up {:?} item(s) from {:?}", ground_stack.count, ground_stack.kind);
                
                // "Pick up" the item by stripping its physical presence components.
                // It now exists purely as a logical entity in the inventory.
                commands.entity(ground_entity)
                    .remove::<GroundItem>()
                    .remove::<Transform>()
                    .remove::<GlobalTransform>()
                    .remove::<Sprite>()
                    .remove::<Shadow>();
                    // Note: You would also remove Sprite, Mesh, Visibility, etc. here.
            } 
            else if ground_stack.count == 0 {
                commands.entity(ground_entity).despawn();
            }
            
        }
    }
}

pub fn spawn_starting_sword(
    mut commands: Commands,
    asset_server: Res<AssetServer>
) {
    commands.spawn((
        ItemStack {
            kind: ItemType::Sword,
            count: 1,
            max: 1,
        },
        Sprite {
            image: asset_server.load("textures/items/sword/sword.png"),
            ..default()
        },
        GroundItem,
        Transform::from_xyz(59.5, 39.5, 0.0), // Spawned near (0, 0)
        Visibility::default(),
        Shadow(Vec2::new(0.,-10.)),
    ));
}