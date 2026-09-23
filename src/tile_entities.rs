use bevy::{camera::visibility::NoFrustumCulling, prelude::*, sprite::Anchor};
use bevy_light_2d::light::PointLight2d;

use crate::{graphics::shadow::Shadow, player::Player, world_control::world_to_int_tile, world_rendering::YSort};

pub struct TileEntityPlugin;

impl Plugin for TileEntityPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<TriggerInteractionEvent>()
            .add_systems(Startup, setup_demo_tile_entities)
            .add_systems(
                Update,
                (
                    handle_interaction_input,
                    sync_tile_pos_to_transform,
                    toggle_torches,
                ),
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

// --- SPECIFIC TILE ENTITY COMPONENTS ---

#[derive(Component, Debug)]
pub struct Torch {
    pub lit: bool,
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
    interactables: Query<(Entity, &TilePos, &Interactable)>,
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
    mut torches: Query<(&mut Torch, &mut PointLight2d, &mut Sprite)>,
    asset_server: Res<AssetServer>,
    mut notification: ResMut<crate::inventory::ActionNotification>,
) {
    for ev in events.read() {
        if let Ok((mut torch, mut light, mut sprite)) = torches.get_mut(ev.entity) {
            torch.lit = !torch.lit;
            (sprite.image, light.intensity) = if torch.lit {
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
        }
    }
}

#[derive(Bundle)]
pub struct TorchBundle {
    pub torch: Torch,
    pub interactable: Interactable,
    pub tile_pos: TilePos,
    pub transform: Transform,
    pub visibility: Visibility,
    pub light: PointLight2d,
    pub sprite: Sprite,
    pub y_sort: YSort,
    pub anchor: Anchor,
    pub no_culling: NoFrustumCulling,
    pub shadow: Shadow
}

impl TorchBundle {
    pub fn new(tile_pos: IVec2, lit: bool, asset_server: &AssetServer) -> Self {
        let world_pos = tile_pos.as_vec2() * 16.0 + Vec2::splat(8.0);

        Self {
            torch: Torch { lit },
            interactable: Interactable { interaction_range: 1.5 },
            tile_pos: TilePos(tile_pos),
            transform: Transform::from_translation(world_pos.extend(1.0)),
            visibility: Visibility::Inherited,
            light: PointLight2d {
                intensity: if lit { 3.0 } else { 0.0 },
                radius: 120.0,
                falloff: 1.5,
                cast_shadows: true,
                color: Color::srgb(1.0, 0.55, 0.2),
                ..default()
            },
            sprite: Sprite {
                image: if lit {
                    asset_server.load("textures/torch/torch.png")
                } else {
                    asset_server.load("textures/torch/torch_unlit.png")
                },
                ..default()
            },
            y_sort: YSort,
            anchor: Anchor::BOTTOM_CENTER,
            no_culling: NoFrustumCulling,
            shadow: Shadow(Vec2::new(0.0, 7.0)),
        }
    }
}

fn setup_demo_tile_entities(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {
    commands.spawn(TorchBundle::new(IVec2::new(3, 3), true, &asset_server));
    commands.spawn(TorchBundle::new(IVec2::new(5, 3), false, &asset_server));
}