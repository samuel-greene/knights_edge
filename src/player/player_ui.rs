use bevy::prelude::*;

use crate::{
    inventory::{format_abilities, ActionNotification, AttackAbility, EatAbility, Inventory, ItemStack, PlaceAbility},
    player::{Health, Player},
};

pub const HOTBAR_SLOTS: usize = 10;

// ---------------------------------------------------------------------------
// UI Marker Components
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct HotbarSlotUi(pub usize);

#[derive(Component)]
pub struct HotbarSlotButton(pub usize);

#[derive(Component)]
pub struct HotbarSlotIcon(pub usize);

#[derive(Component)]
pub struct HotbarSlotCount(pub usize);

#[derive(Component)]
pub struct SelectedItemNameText;

#[derive(Component)]
pub struct SelectedItemAbilitiesText;

#[derive(Component)]
pub struct ActionNotificationUiText;

#[derive(Component)]
pub struct HealthBarFill;

#[derive(Component)]
pub struct HealthBarText;

#[derive(Component)]
pub struct InventoryModal;

#[derive(Component)]
pub struct InventoryModalRow(pub usize);

// ---------------------------------------------------------------------------
// Setup UI System
// ---------------------------------------------------------------------------

pub fn setup_ui(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
) {

    // Root UI container spanning whole screen
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexStart,
                padding: UiRect::all(Val::Px(12.0)),
                ..default()
            },
            BackgroundColor(Color::NONE),
        ))
        .with_children(|root| {
            // ---------------------------------------------------------------
            // Top Section: Action Notification Banner & Help
            // ---------------------------------------------------------------
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|top_row| {
                // Action notification pill
                top_row
                    .spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.08, 0.12, 0.85)),
                        BorderColor::all(Color::srgba(0.4, 0.4, 0.55, 0.7)),
                    ))
                    .with_children(|banner| {
                        banner.spawn((
                            Text::new("Welcome! Press 1-9 to select items, LMB to use, Q to drop, I for inventory."),
                            TextFont {
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.9, 0.4)),
                            ActionNotificationUiText,
                        ));
                    });

                // Top-right Keybind Hint
                top_row
                    .spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.7)),
                    ))
                    .with_children(|hint| {
                        hint.spawn((
                            Text::new("[I] Inventory  •  [1-9] Select  •  [LMB] Use  •  [Q] Drop  •  [H] Hurt Player"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.7, 0.7, 0.75)),
                        ));
                    });
            });

            // ---------------------------------------------------------------
            // Center Section: Expandable Detailed Inventory Modal (Toggled with I)
            // ---------------------------------------------------------------
            root.spawn((
                Node {
                    width: Val::Px(520.0),
                    align_self: AlignSelf::Center,
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(16.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    row_gap: Val::Px(8.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.07, 0.08, 0.12, 0.96)),
                BorderColor::all(Color::srgb(0.45, 0.5, 0.7)),
                Visibility::Hidden,
                InventoryModal,
            ))
            .with_children(|modal| {
                // Modal Header
                modal.spawn((
                    Text::new("🎒 PLAYER INVENTORY (Press [I] to Close)"),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.85, 0.3)),
                ));

                modal.spawn((
                    Text::new("List of items and their abilities:"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.65, 0.65, 0.75)),
                ));

                // 10 Inventory items list container
                modal
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            margin: UiRect::vertical(Val::Px(4.0)),
                            ..default()
                        },
                    ))
                    .with_children(|list| {
                        for i in 0..HOTBAR_SLOTS {
                            list.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    border_radius: BorderRadius::all(Val::Px(4.0)),
                                    justify_content: JustifyContent::SpaceBetween,
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.12, 0.13, 0.18, 0.8)),
                                BorderColor::all(Color::srgba(0.25, 0.25, 0.35, 0.5)),
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    Text::new(format!("Slot {}: (Empty)", i + 1)),
                                    TextFont {
                                        font_size: FontSize::Px(12.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.85, 0.85, 0.9)),
                                    InventoryModalRow(i),
                                ));
                            });
                        }
                    });

                modal.spawn((
                    Text::new("Controls: [1-9, 0] Select Slot  •  [LMB] Use Ability  •  [Q] Drop Item"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.5, 0.8, 0.5)),
                ));
            });

            // ---------------------------------------------------------------
            // Bottom Section: Status Bar + Health Bar + Center Hotbar
            // ---------------------------------------------------------------
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::FlexEnd,
                    ..default()
                },
            ))
            .with_children(|bottom_row| {
                // Left Column: Player Stats & Status Bar
                bottom_row
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(6.0),
                            align_items: AlignItems::FlexStart,
                            ..default()
                        },
                    ))
                    .with_children(|left_col| {
                        // Health Bar Box
                        left_col
                            .spawn((
                                Node {
                                    width: Val::Px(180.0),
                                    height: Val::Px(20.0),
                                    border: UiRect::all(Val::Px(1.5)),
                                    border_radius: BorderRadius::all(Val::Px(4.0)),
                                    overflow: Overflow::clip(),
                                    position_type: PositionType::Relative,
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.18, 0.05, 0.05, 0.9)),
                                BorderColor::all(Color::srgb(0.6, 0.2, 0.2)),
                            ))
                            .with_children(|hp_bar| {
                                // Health Fill
                                hp_bar.spawn((
                                    Node {
                                        width: Val::Percent(75.0),
                                        height: Val::Percent(100.0),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(0.85, 0.2, 0.2)),
                                    HealthBarFill,
                                ));

                                // Health Text overlaid
                                hp_bar.spawn((
                                    Node {
                                        position_type: PositionType::Absolute,
                                        width: Val::Percent(100.0),
                                        height: Val::Percent(100.0),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    Text::new("HP: 75 / 100"),
                                    TextFont {
                                        font_size: FontSize::Px(11.0),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                    HealthBarText,
                                ));
                            });

                        // Existing Status Bar Image
                        left_col.spawn((
                            Node {
                                width: Val::Px(250.0),
                                ..default()
                            },
                            ImageNode::new(asset_server.load("ui/status_bar.png")),
                        ));
                    });

                // Center Column: Hotbar & Selected Item Details
                bottom_row
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: Val::Px(6.0),
                            margin: UiRect::bottom(Val::Px(4.0)),
                            ..default()
                        },
                    ))
                    .with_children(|center_col| {
                        // Selected Item Details Panel
                        center_col
                            .spawn((
                                Node {
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    border_radius: BorderRadius::all(Val::Px(6.0)),
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    row_gap: Val::Px(2.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.06, 0.06, 0.1, 0.9)),
                                BorderColor::all(Color::srgba(0.35, 0.35, 0.5, 0.6)),
                            ))
                            .with_children(|item_info| {
                                item_info.spawn((
                                    Text::new("Iron Sword (x1)"),
                                    TextFont {
                                        font_size: FontSize::Px(13.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(1.0, 0.85, 0.25)),
                                    SelectedItemNameText,
                                ));

                                item_info.spawn((
                                    Text::new("Abilities: [LMB] Attack (20 dmg, 0.35s cd)  •  [Q] Drop"),
                                    TextFont {
                                        font_size: FontSize::Px(11.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.65, 0.9, 0.65)),
                                    SelectedItemAbilitiesText,
                                ));
                            });

                        // 10 Hotbar Slots Row
                        center_col
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(5.0),
                                    padding: UiRect::all(Val::Px(4.0)),
                                    border_radius: BorderRadius::all(Val::Px(8.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.04, 0.04, 0.06, 0.8)),
                            ))
                            .with_children(|hotbar| {
                                for i in 0..HOTBAR_SLOTS {
                                    let slot_num_str = if i == 9 { "0".to_string() } else { (i + 1).to_string() };

                                    hotbar
                                        .spawn((
                                            Button,
                                            Node {
                                                width: Val::Px(46.0),
                                                height: Val::Px(46.0),
                                                border: UiRect::all(Val::Px(2.0)),
                                                border_radius: BorderRadius::all(Val::Px(6.0)),
                                                justify_content: JustifyContent::Center,
                                                align_items: AlignItems::Center,
                                                position_type: PositionType::Relative,
                                                ..default()
                                            },
                                            BackgroundColor(Color::srgba(0.12, 0.12, 0.17, 0.9)),
                                            BorderColor::all(Color::srgba(0.3, 0.3, 0.4, 0.7)),
                                            HotbarSlotUi(i),
                                            HotbarSlotButton(i),
                                        ))
                                        .with_children(|slot| {
                                            // Slot Number Label (top-left)
                                            slot.spawn((
                                                Node {
                                                    position_type: PositionType::Absolute,
                                                    top: Val::Px(2.0),
                                                    left: Val::Px(4.0),
                                                    ..default()
                                                },
                                                Text::new(slot_num_str),
                                                TextFont {
                                                    font_size: FontSize::Px(10.0),
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(0.65, 0.65, 0.75)),
                                            ));

                                            // Item Icon (center)
                                            slot.spawn((
                                                Node {
                                                    width: Val::Px(28.0),
                                                    height: Val::Px(28.0),
                                                    ..default()
                                                },
                                                ImageNode::new(asset_server.load("textures/items/sword/sword.png")),
                                                Visibility::Hidden,
                                                HotbarSlotIcon(i),
                                            ));

                                            // Stack Count Badge (bottom-right)
                                            slot.spawn((
                                                Node {
                                                    position_type: PositionType::Absolute,
                                                    bottom: Val::Px(2.0),
                                                    right: Val::Px(4.0),
                                                    ..default()
                                                },
                                                Text::new(""),
                                                TextFont {
                                                    font_size: FontSize::Px(11.0),
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(1.0, 1.0, 0.8)),
                                                HotbarSlotCount(i),
                                            ));
                                        });
                                }
                            });
                    });

                // Right spacer to balance bottom row
                bottom_row.spawn((
                    Node {
                        width: Val::Px(250.0),
                        ..default()
                    },
                ));
            });
        });
}

// ---------------------------------------------------------------------------
// Update UI Systems
// ---------------------------------------------------------------------------

pub fn update_notification_ui(
    notification: Res<ActionNotification>,
    mut notif_text_q: Query<(&mut Text, &mut TextColor), With<ActionNotificationUiText>>,
) {
    let Ok((mut notif_text, mut notif_color)) = notif_text_q.single_mut() else {
        return;
    };

    if notification.timer.is_finished() {
        notif_text.0 = "Press [1-9] to select, [LMB] to use ability, [Q] to drop, [I] for inventory bag.".to_string();
        notif_color.0 = Color::srgb(0.7, 0.7, 0.8);
    } else {
        notif_text.0 = notification.message.clone();
        notif_color.0 = Color::srgb(1.0, 0.92, 0.4);
    }
}

pub fn update_health_ui(
    player_q: Query<&Health, With<Player>>,
    mut hp_fill_q: Query<&mut Node, With<HealthBarFill>>,
    mut hp_text_q: Query<&mut Text, With<HealthBarText>>,
) {
    let Ok(health) = player_q.single() else {
        return;
    };

    let hp_fraction = health.fraction();
    if let Ok(mut fill_node) = hp_fill_q.single_mut() {
        fill_node.width = Val::Percent(hp_fraction * 100.0);
    }
    if let Ok(mut hp_text) = hp_text_q.single_mut() {
        hp_text.0 = format!("HP: {:.0} / {:.0}", health.current, health.max);
    }
}

pub fn update_hotbar_slots_ui(
    asset_server: Res<AssetServer>,
    player_q: Query<&Inventory, With<Player>>,
    item_stacks: Query<&ItemStack>,
    mut slot_borders: Query<(&HotbarSlotUi, &mut BorderColor, &mut BackgroundColor)>,
    mut slot_icons: Query<(&HotbarSlotIcon, &mut ImageNode, &mut Visibility)>,
    mut slot_counts: Query<(&HotbarSlotCount, &mut Text)>,
) {
    let Ok(inventory) = player_q.single() else {
        return;
    };

    // Update Hotbar Slot borders and highlight
    for (slot_ui, mut border, mut bg) in &mut slot_borders {
        if slot_ui.0 == inventory.selected_slot {
            *border = BorderColor::all(Color::srgb(1.0, 0.82, 0.15));
            *bg = BackgroundColor(Color::srgba(0.2, 0.2, 0.28, 0.95));
        } else {
            *border = BorderColor::all(Color::srgba(0.3, 0.3, 0.42, 0.6));
            *bg = BackgroundColor(Color::srgba(0.1, 0.1, 0.14, 0.88));
        }
    }

    // Update Hotbar Slot Icons
    for (icon_ui, mut img_node, mut vis) in &mut slot_icons {
        if let Some(&item_entity) = inventory.items.get(icon_ui.0) {
            if let Ok(stack) = item_stacks.get(item_entity) {
                img_node.image = asset_server.load(stack.kind.icon_path());
                *vis = Visibility::Inherited;
            } else {
                *vis = Visibility::Hidden;
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }

    // Update Hotbar Slot Counts
    for (count_ui, mut count_text) in &mut slot_counts {
        if let Some(&item_entity) = inventory.items.get(count_ui.0) {
            if let Ok(stack) = item_stacks.get(item_entity) {
                if stack.count > 1 {
                    count_text.0 = format!("{}", stack.count);
                } else {
                    count_text.0.clear();
                }
            } else {
                count_text.0.clear();
            }
        } else {
            count_text.0.clear();
        }
    }
}

pub fn update_selected_item_ui(
    player_q: Query<&Inventory, With<Player>>,
    item_stacks: Query<&ItemStack>,
    attack_abilities: Query<&AttackAbility>,
    eat_abilities: Query<&EatAbility>,
    place_abilities: Query<&PlaceAbility>,
    mut texts: Query<(&mut Text, Option<&SelectedItemNameText>, Option<&SelectedItemAbilitiesText>)>,
) {
    let Ok(inventory) = player_q.single() else {
        return;
    };

    let selected_item = inventory.selected_item();
    let mut item_name_str = format!("Slot {}: (Empty)", inventory.selected_slot + 1);
    let mut abilities_str = "No abilities (empty slot). Use [1-9] to select, [Q] to drop.".to_string();

    if let Some(item_entity) = selected_item {
        if let Ok(stack) = item_stacks.get(item_entity) {
            item_name_str = format!("Slot {}: {} (x{})", inventory.selected_slot + 1, stack.kind.name(), stack.count);

            let attack = attack_abilities.get(item_entity).ok();
            let eat = eat_abilities.get(item_entity).ok();
            let place = place_abilities.get(item_entity).ok();
            let ab_desc = format_abilities(attack, eat, place);
            abilities_str = format!("Abilities: {}  •  [Q] Drop", ab_desc);
        }
    }

    for (mut text, is_name, is_ability) in &mut texts {
        if is_name.is_some() {
            text.0 = item_name_str.clone();
        } else if is_ability.is_some() {
            text.0 = abilities_str.clone();
        }
    }
}

pub fn update_inventory_modal_ui(
    player_q: Query<&Inventory, With<Player>>,
    item_stacks: Query<&ItemStack>,
    attack_abilities: Query<&AttackAbility>,
    eat_abilities: Query<&EatAbility>,
    place_abilities: Query<&PlaceAbility>,
    modal_vis: Query<&Visibility, With<InventoryModal>>,
    mut modal_rows: Query<(&InventoryModalRow, &mut Text)>,
) {
    if let Ok(vis) = modal_vis.single() {
        if *vis == Visibility::Hidden {
            return;
        }
    }

    let Ok(inventory) = player_q.single() else {
        return;
    };

    for (row_ui, mut row_text) in &mut modal_rows {
        let slot_idx = row_ui.0;
        let prefix = if slot_idx == inventory.selected_slot { "▶ " } else { "  " };

        if let Some(&item_entity) = inventory.items.get(slot_idx) {
            if let Ok(stack) = item_stacks.get(item_entity) {
                let attack = attack_abilities.get(item_entity).ok();
                let eat = eat_abilities.get(item_entity).ok();
                let place = place_abilities.get(item_entity).ok();
                let ab_desc = format_abilities(attack, eat, place);

                row_text.0 = format!(
                    "{}[{}] {}  •  Count: {}/{}  •  Abilities: {}  -  {}",
                    prefix,
                    slot_idx + 1,
                    stack.kind.name(),
                    stack.count,
                    stack.max,
                    ab_desc,
                    stack.kind.description()
                );
            } else {
                row_text.0 = format!("{}[{}] (Empty)", prefix, slot_idx + 1);
            }
        } else {
            row_text.0 = format!("{}[{}] (Empty)", prefix, slot_idx + 1);
        }
    }
}

pub fn handle_hotbar_slot_clicks(
    interactions: Query<(&Interaction, &HotbarSlotButton), Changed<Interaction>>,
    mut player_q: Query<&mut Inventory, With<Player>>,
) {
    let Ok(mut inventory) = player_q.single_mut() else {
        return;
    };

    for (interaction, slot_btn) in &interactions {
        if *interaction == Interaction::Pressed {
            inventory.select_slot(slot_btn.0);
        }
    }
}

pub fn toggle_inventory_modal(
    keys: Res<ButtonInput<KeyCode>>,
    mut modal_q: Query<&mut Visibility, With<InventoryModal>>,
) {
    if keys.just_pressed(KeyCode::KeyI) || keys.just_pressed(KeyCode::Tab) {
        for mut vis in &mut modal_q {
            *vis = match *vis {
                Visibility::Hidden => Visibility::Inherited,
                _ => Visibility::Hidden,
            };
        }
    }
}