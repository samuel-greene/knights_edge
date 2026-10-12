use bevy::{input::mouse::MouseWheel, prelude::*};

use crate::{
    inventory::{Inventory, ItemStack},
    player::{player_camera::PlayerCamera, Health, Player},
};

#[derive(Component)]
pub struct HeldItemIcon;
#[derive(Component)]
pub struct HeldItemName;
#[derive(Component)]
pub struct HeldItemCount;
#[derive(Component)]
pub struct PlayerHealthBar;
#[derive(Component)]
pub struct HealthBarFill;

/// Creates the only persistent HUD elements: the held-item card and the
/// compact health bar that follows the player in screen space.
pub fn setup_ui(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                bottom: Val::Px(14.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(7.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.05, 0.08, 0.82)),
            BorderColor::all(Color::srgba(0.55, 0.58, 0.68, 0.65)),
        ))
        .with_children(|panel| {
            panel.spawn((
                Node { width: Val::Px(32.0), height: Val::Px(32.0), ..default() },
                ImageNode::new(asset_server.load("textures/items/sword/sword.png")),
                Visibility::Hidden,
                HeldItemIcon,
            ));
            panel.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(1.0), ..default() })
                .with_children(|details| {
                    details.spawn((
                        Text::new("Empty Hands"),
                        TextFont { font_size: FontSize::Px(13.0), ..default() },
                        TextColor(Color::srgb(0.84, 0.86, 0.91)),
                        HeldItemName,
                    ));
                    details.spawn((
                        Text::new(""),
                        TextFont { font_size: FontSize::Px(11.0), ..default() },
                        TextColor(Color::srgb(1.0, 0.88, 0.45)),
                        HeldItemCount,
                    ));
                });
        });

    commands
        .spawn((
            Node {
                width: Val::Px(42.0), height: Val::Px(5.0),
                position_type: PositionType::Absolute,
                overflow: Overflow::clip(),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.12, 0.02, 0.02, 0.8)),
            BorderColor::all(Color::srgba(0.1, 0.0, 0.0, 0.9)),
            Visibility::Hidden,
            PlayerHealthBar,
        ))
        .with_children(|bar| {
            bar.spawn((
                Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                BackgroundColor(Color::srgb(0.88, 0.16, 0.14)),
                HealthBarFill,
            ));
        });
}

pub fn cycle_held_item_with_mouse_wheel(
    mut mouse_wheel_events: MessageReader<MouseWheel>,
    mut player_q: Query<&mut Inventory, With<Player>>,
) {
    let Ok(mut inventory) = player_q.single_mut() else { return; };
    for event in mouse_wheel_events.read() {
        if event.y != 0.0 {
            inventory.cycle_slot(if event.y > 0.0 { -1 } else { 1 });
        }
    }
}

pub fn update_held_item_ui(
    asset_server: Res<AssetServer>,
    player_q: Query<&Inventory, With<Player>>,
    item_stacks: Query<&ItemStack>,
    mut icon_q: Query<(&mut ImageNode, &mut Visibility), With<HeldItemIcon>>,
    mut name_q: Query<&mut Text, (With<HeldItemName>, Without<HeldItemCount>)>,
    mut count_q: Query<&mut Text, (With<HeldItemCount>, Without<HeldItemName>)>,
) {
    let Ok(inventory) = player_q.single() else { return; };
    let held_stack = inventory.selected_item().and_then(|item| item_stacks.get(item).ok());
    let (name, count, icon_path) = match held_stack {
        Some(stack) => (
            stack.kind.name().to_string(),
            if stack.count > 1 { format!("x{}", stack.count) } else { String::new() },
            Some(stack.kind.icon_path()),
        ),
        None => ("Empty Hands".to_string(), String::new(), None),
    };
    if let Ok((mut image, mut visibility)) = icon_q.single_mut() {
        if let Some(path) = icon_path {
            image.image = asset_server.load(path);
            *visibility = Visibility::Inherited;
        } else { *visibility = Visibility::Hidden; }
    }
    if let Ok(mut text) = name_q.single_mut() { text.0 = name; }
    if let Ok(mut text) = count_q.single_mut() { text.0 = count; }
}

pub fn update_player_health_bar(
    player_q: Query<(&Health, &GlobalTransform), With<Player>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    mut bar_q: Query<
        (&mut Node, &mut Visibility),
        (With<PlayerHealthBar>, Without<HealthBarFill>),
    >,
    mut fill_q: Query<&mut Node, (With<HealthBarFill>, Without<PlayerHealthBar>)>,
) {
    let (Ok((health, player_transform)), Ok((camera, camera_transform)), Ok((mut bar, mut visibility))) =
        (player_q.single(), camera_q.single(), bar_q.single_mut())
    else { return; };

    let bar_center = player_transform.translation() + Vec3::Y * 26.0;
    let Ok(screen_pos) = camera.world_to_viewport(camera_transform, bar_center) else {
        *visibility = Visibility::Hidden;
        return;
    };
    bar.left = Val::Px(screen_pos.x - 21.0);
    bar.top = Val::Px(screen_pos.y - 10.0);
    *visibility = Visibility::Inherited;
    if let Ok(mut fill) = fill_q.single_mut() {
        fill.width = Val::Percent(health.fraction() * 100.0);
    }
}
