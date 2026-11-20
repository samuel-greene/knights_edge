use bevy::{
    input::mouse::{MouseScrollUnit, MouseWheel},
    prelude::*,
};

use crate::{
    inventory::{Inventory, ItemStack, ItemType},
    player::{Health, Player, player_camera::PlayerCamera},
};

const DIAL_ICON_SIZE: f32 = 48.0;
const DIAL_COUNT_FONT_SIZE: f32 = DIAL_ICON_SIZE * 0.25;
const DIAL_SNAP_SPEED: f32 = 20.0;
const DIAL_NUMBER_KEY_SNAP_SPEED: f32 = 36.0;
const PIXELS_PER_SLOT: f32 = 48.0;
const DIAL_SCREEN_OFFSET: Vec2 = Vec2::new(4.0, 48.0);

#[derive(Component)]
pub struct ItemDialRoot;

#[derive(Component)]
pub struct ItemDialIcon(i32);

#[derive(Component)]
pub struct ItemDialCount;

/// Ease a continuous cursor between the first and last inventory slots.
#[derive(Resource, Default)]
pub struct ItemDial {
    position: f32,
    target: f32,
    scroll_remainder: f32,
    items: Vec<Entity>,
    selected_slot: usize,
    quick_snap: bool,
}

impl ItemDial {
    fn sync_inventory(&mut self, inventory: &Inventory) {
        if self.items != inventory.items {
            self.items.clone_from(&inventory.items);
            self.position = inventory.selected_slot as f32;
            self.target = self.position;
            self.scroll_remainder = 0.0;
            self.quick_snap = false;
        } else if self.selected_slot != inventory.selected_slot && !self.items.is_empty() {
            self.target = inventory.selected_slot as f32;
        }
        self.selected_slot = inventory.selected_slot;
    }

    fn scroll(&mut self, inventory: &mut Inventory, amount: f32) {
        if inventory.items.len() < 2 || !amount.is_finite() {
            self.scroll_remainder = 0.0;
            return;
        }
        // Reversing direction should respond immediately, rather than first
        // having to cancel a partial trackpad gesture in the old direction.
        if self.scroll_remainder * amount < 0.0 {
            self.scroll_remainder = 0.0;
        }
        self.scroll_remainder += amount;
        let steps = self.scroll_remainder.trunc() as i32;
        if steps != 0 {
            self.scroll_remainder -= steps as f32;
            inventory.cycle_slot(steps);
            self.selected_slot = inventory.selected_slot;
            self.target = inventory.selected_slot as f32;
            self.quick_snap = false;
        }
    }

    fn select_slot(&mut self, inventory: &mut Inventory, slot: usize) {
        if slot >= inventory.items.len() {
            return;
        }
        inventory.selected_slot = slot;
        self.selected_slot = slot;
        self.scroll_remainder = 0.0;
        self.target = slot as f32;
        self.quick_snap = true;
    }

    fn animate(&mut self, delta_secs: f32) {
        let snap_speed = if self.quick_snap {
            DIAL_NUMBER_KEY_SNAP_SPEED
        } else {
            DIAL_SNAP_SPEED
        };
        self.position =
            self.target + (self.position - self.target) * (-snap_speed * delta_secs).exp();
        if (self.position - self.target).abs() < 0.001 {
            self.position = self.target;
        }
    }
}

fn dial_icon_presentation(offset: f32) -> (Vec2, f32) {
    let distance = offset.abs();
    // Interpolate the requested opacity stops with zero slope at each slot.
    let stops = [0.75, 0.25, 0.05, 0.0];
    let segment = (distance.floor() as usize).min(2);
    let t = (distance - segment as f32).clamp(0.0, 1.0);
    let eased = t * t * (3.0 - 2.0 * t);
    let opacity = stops[segment] + (stops[segment + 1] - stops[segment]) * eased;

    // A vertical slice of a wheel: icons tuck in toward the player as they
    // round the top/bottom, rather than travelling along a straight list.
    let angle = offset.clamp(-3.0, 3.0) * 0.6;
    let position = Vec2::new(
        44.0 + DIAL_ICON_SIZE * 0.5 - DIAL_ICON_SIZE * 1.5 * (1.0 - angle.cos()),
        DIAL_ICON_SIZE * 1.85 * angle.sin(),
    );
    (position, opacity)
}

fn dial_icon_node(position: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        width: Val::Px(DIAL_ICON_SIZE),
        height: Val::Px(DIAL_ICON_SIZE),
        left: Val::Px(position.x - DIAL_ICON_SIZE * 0.5),
        top: Val::Px(position.y - DIAL_ICON_SIZE * 0.5),
        ..default()
    }
}

#[derive(Component)]
pub struct PlayerHealthBar;
#[derive(Component)]
pub struct HealthBarFill;

/// Inventory icon dial and the compact health bar, both following the player.
pub fn setup_ui(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(0.0),
                height: Val::Px(0.0),
                ..default()
            },
            Visibility::Hidden,
            ItemDialRoot,
        ))
        .with_children(|dial| {
            for lane in -3..=3 {
                dial.spawn((
                    dial_icon_node(Vec2::ZERO),
                    ImageNode::default(),
                    ItemDialIcon(lane),
                ))
                .with_children(|icon| {
                    icon.spawn((
                        Text::new(""),
                        TextLayout {
                            linebreak: bevy::text::LineBreak::NoWrap,
                            ..default()
                        },
                        TextFont {
                            font_size: FontSize::Px(DIAL_COUNT_FONT_SIZE),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                        TextShadow {
                            offset: Vec2::ONE,
                            color: Color::BLACK,
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(100.0),
                            top: Val::Percent(100.0),
                            ..default()
                        },
                        UiTransform::from_xy(Val::Px(-4.0), Val::Px(-4.0)),
                        Visibility::Hidden,
                        ItemDialCount,
                    ));
                });
            }
        });

    commands
        .spawn((
            Node {
                width: Val::Px(42.0),
                height: Val::Px(5.0),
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
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.88, 0.16, 0.14)),
                HealthBarFill,
            ));
        });
}

pub fn handle_item_dial_input(
    mut mouse_wheel_events: MessageReader<MouseWheel>,
    keys: Res<ButtonInput<KeyCode>>,
    mut player_q: Query<&mut Inventory, With<Player>>,
    mut dial: ResMut<ItemDial>,
    debug_mode: Option<Res<crate::debug::DisplayMode>>,
) {
    let Ok(mut inventory) = player_q.single_mut() else {
        mouse_wheel_events.clear();
        return;
    };
    dial.sync_inventory(&inventory);
    for event in mouse_wheel_events.read() {
        let amount = match event.unit {
            MouseScrollUnit::Line => -event.y,
            MouseScrollUnit::Pixel => -event.y / PIXELS_PER_SLOT,
        };
        dial.scroll(&mut inventory, amount);
    }

    // Number keys belong to the selected diagnostic screen in full debug mode.
    // Mouse-wheel inventory selection remains available there.
    if debug_mode.is_some_and(|mode| matches!(*mode, crate::debug::DisplayMode::Developer)) { return; }

    // The tenth item uses 0, matching the usual ten-slot number-row layout.
    let number_keys = [
        (KeyCode::Digit1, KeyCode::Numpad1),
        (KeyCode::Digit2, KeyCode::Numpad2),
        (KeyCode::Digit3, KeyCode::Numpad3),
        (KeyCode::Digit4, KeyCode::Numpad4),
        (KeyCode::Digit5, KeyCode::Numpad5),
        (KeyCode::Digit6, KeyCode::Numpad6),
        (KeyCode::Digit7, KeyCode::Numpad7),
        (KeyCode::Digit8, KeyCode::Numpad8),
        (KeyCode::Digit9, KeyCode::Numpad9),
        (KeyCode::Digit0, KeyCode::Numpad0),
    ];
    if let Some(slot) = number_keys
        .iter()
        .position(|&(row, pad)| keys.any_just_pressed([row, pad]))
    {
        dial.select_slot(&mut inventory, slot);
    }
}

pub fn update_held_item_ui(
    asset_server: Res<AssetServer>,
    time: Res<Time>,
    ui_scale: Res<UiScale>,
    mut dial: ResMut<ItemDial>,
    player_q: Query<(&Inventory, &Transform), With<Player>>,
    camera_q: Query<(&Camera, &Transform), With<PlayerCamera>>,
    item_stacks: Query<&ItemStack>,
    mut root_q: Query<(&mut Node, &mut Visibility), (With<ItemDialRoot>, Without<ItemDialCount>)>,
    mut icon_q: Query<(&ItemDialIcon, &mut Node, &mut ImageNode, &Children), Without<ItemDialRoot>>,
    mut count_q: Query<
        (&mut Text, &mut TextColor, &mut TextShadow, &mut Visibility),
        With<ItemDialCount>,
    >,
) {
    let Ok((mut root, mut visibility)) = root_q.single_mut() else {
        return;
    };
    let (Ok((inventory, player_transform)), Ok((camera, camera_transform))) =
        (player_q.single(), camera_q.single())
    else {
        *visibility = Visibility::Hidden;
        return;
    };
    dial.sync_inventory(inventory);
    dial.animate(time.delta_secs());

    // These entities are world roots. Use their current local transforms so the
    // UI follows this frame's movement/camera, before UI layout runs.
    let head_position = player_transform.translation + Vec3::Y * 24.0;
    let Ok(screen_pos) =
        camera.world_to_viewport(&GlobalTransform::from(*camera_transform), head_position)
    else {
        *visibility = Visibility::Hidden;
        return;
    };
    root.left = Val::Px(screen_pos.x / ui_scale.0 + DIAL_SCREEN_OFFSET.x);
    root.top = Val::Px(screen_pos.y / ui_scale.0 + DIAL_SCREEN_OFFSET.y);
    *visibility = if inventory.items.is_empty() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };

    if inventory.items.is_empty() {
        return;
    }
    for (lane, mut node, mut image, children) in &mut icon_q {
        let virtual_slot = dial.position.floor() as i32 + lane.0;
        let offset = virtual_slot as f32 - dial.position;
        let (position, opacity) = dial_icon_presentation(offset);
        let stack = inventory
            .items
            .get(virtual_slot as usize)
            .and_then(|item| item_stacks.get(*item).ok());
        if let Some(stack) = stack {
            // The torch is a padded 16x32 world sprite. Fit its visible art to
            // the icon box without stretching it or changing the world asset.
            let rect = match stack.kind {
                ItemType::Torch => Some(Rect::new(5.0, 16.0, 11.0, 29.0)),
                _ => None,
            };
            let size = rect.map_or(Vec2::splat(DIAL_ICON_SIZE), |rect| {
                let size = rect.size();
                size * (DIAL_ICON_SIZE / size.max_element())
            });
            node.width = Val::Px(size.x);
            node.height = Val::Px(size.y);
            node.left = Val::Px(position.x - size.x * 0.5);
            node.top = Val::Px(position.y - size.y * 0.5);
            image.rect = rect;
            image.color = Color::srgba(1.0, 1.0, 1.0, opacity);
            let handle = asset_server.load(stack.kind.icon_path());
            if image.image != handle {
                image.image = handle;
            }
        } else {
            image.color = Color::NONE;
        }
        for child in children.iter() {
            let Ok((mut text, mut color, mut shadow, mut visibility)) = count_q.get_mut(child)
            else {
                continue;
            };
            if let Some(stack) = stack.filter(|stack| stack.count > 1 && opacity > 0.0) {
                let label = format!("x{}", stack.count);
                if text.0 != label {
                    text.0 = label;
                }
                color.0.set_alpha(opacity);
                shadow.color.set_alpha(opacity);
                *visibility = Visibility::Inherited;
            } else {
                *visibility = Visibility::Hidden;
            }
        }
    }
}

pub fn update_player_health_bar(
    player_q: Query<(&Health, &GlobalTransform), With<Player>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    mut bar_q: Query<(&mut Node, &mut Visibility), (With<PlayerHealthBar>, Without<HealthBarFill>)>,
    mut fill_q: Query<&mut Node, (With<HealthBarFill>, Without<PlayerHealthBar>)>,
) {
    let (
        Ok((health, player_transform)),
        Ok((camera, camera_transform)),
        Ok((mut bar, mut visibility)),
    ) = (player_q.single(), camera_q.single(), bar_q.single_mut())
    else {
        return;
    };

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

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory(count: usize) -> Inventory {
        let mut world = World::new();
        Inventory {
            items: (0..count).map(|_| world.spawn_empty().id()).collect(),
            ..default()
        }
    }

    #[test]
    fn opacity_stops_follow_a_curved_dial() {
        for (offset, expected) in [(0.0, 0.75), (1.0, 0.25), (2.0, 0.05), (3.0, 0.0)] {
            let (position, opacity) = dial_icon_presentation(offset);
            let (opposite, opposite_opacity) = dial_icon_presentation(-offset);
            assert!((opacity - expected).abs() < 0.0001);
            assert_eq!(opacity, opposite_opacity);
            assert_eq!(position.x, opposite.x);
            assert_eq!(position.y, -opposite.y);
            if offset > 0.0 {
                assert!(position.x < dial_icon_presentation(0.0).0.x);
            }
        }
    }

    #[test]
    fn settled_small_inventories_show_each_item_only_once() {
        for count in 1..=10 {
            for selected in 0..count {
                let mut visible_per_item = vec![0; count];
                for lane in -3..=3 {
                    let virtual_slot = selected as i32 + lane;
                    let (_, opacity) = dial_icon_presentation(lane as f32);
                    if opacity > 0.0001 && (0..count as i32).contains(&virtual_slot) {
                        visible_per_item[virtual_slot as usize] += 1;
                    }
                }
                assert_eq!(visible_per_item[selected], 1);
                assert!(visible_per_item.iter().all(|copies| *copies <= 1));
            }
        }
    }

    #[test]
    fn scrolling_stops_at_inventory_ends() {
        let mut inventory = inventory(5);
        let mut dial = ItemDial::default();
        dial.sync_inventory(&inventory);
        dial.scroll(&mut inventory, -1.0);
        assert_eq!(inventory.selected_slot, 0);
        assert_eq!(dial.target, 0.0);
        dial.scroll(&mut inventory, 3.0);
        assert_eq!(inventory.selected_slot, 3);
        assert_eq!(dial.target, 3.0);
        dial.animate(0.01);
        assert!(dial.position > 0.0 && dial.position < 3.0);
        dial.scroll(&mut inventory, 20.0);
        assert_eq!(inventory.selected_slot, 4);
        assert_eq!(dial.target, 4.0);
        dial.animate(1.0);
        assert_eq!(dial.position, 4.0);
        dial.scroll(&mut inventory, 1.0);
        assert_eq!(inventory.selected_slot, 4);
        assert_eq!(dial.target, 4.0);
        dial.scroll(&mut inventory, -20.0);
        assert_eq!(inventory.selected_slot, 0);
        assert_eq!(dial.target, 0.0);
    }

    #[test]
    fn fractional_scroll_accumulates_and_reverses_without_dead_travel() {
        let mut inventory = inventory(5);
        let mut dial = ItemDial::default();
        dial.sync_inventory(&inventory);
        dial.scroll(&mut inventory, 0.4);
        dial.scroll(&mut inventory, 0.7);
        assert_eq!(inventory.selected_slot, 1);
        dial.scroll(&mut inventory, 0.6);
        dial.scroll(&mut inventory, -1.0);
        assert_eq!(inventory.selected_slot, 0);
        assert_eq!(dial.target, 0.0);
    }

    #[test]
    fn number_row_and_numpad_select_all_ten_slots() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ItemDial>()
            .add_message::<MouseWheel>()
            .add_systems(Update, handle_item_dial_input);
        let player = app.world_mut().spawn((Player, inventory(10))).id();

        for keys in [
            [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
                KeyCode::Digit9,
                KeyCode::Digit0,
            ],
            [
                KeyCode::Numpad1,
                KeyCode::Numpad2,
                KeyCode::Numpad3,
                KeyCode::Numpad4,
                KeyCode::Numpad5,
                KeyCode::Numpad6,
                KeyCode::Numpad7,
                KeyCode::Numpad8,
                KeyCode::Numpad9,
                KeyCode::Numpad0,
            ],
        ] {
            for (slot, key) in keys.into_iter().enumerate() {
                let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                *input = ButtonInput::default();
                input.press(key);
                app.update();
                assert_eq!(
                    app.world().get::<Inventory>(player).unwrap().selected_slot,
                    slot
                );
                assert!(app.world().resource::<ItemDial>().quick_snap);
            }
        }
    }

    #[test]
    fn full_debug_number_keys_leave_inventory_selection_unchanged() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ItemDial>()
            .insert_resource(crate::debug::DisplayMode::Developer)
            .add_message::<MouseWheel>()
            .add_systems(Update, handle_item_dial_input);
        let mut items = inventory(10);
        items.selected_slot = 5;
        let player = app.world_mut().spawn((Player, items)).id();
        for key in [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Numpad1,
            KeyCode::Numpad2,
            KeyCode::Numpad3,
        ] {
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.reset_all();
            input.press(key);
            app.update();
            assert_eq!(app.world().get::<Inventory>(player).unwrap().selected_slot, 5);
        }
        app.insert_resource(crate::debug::DisplayMode::Normal);
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.reset_all();
        input.press(KeyCode::Digit2);
        app.update();
        assert_eq!(app.world().get::<Inventory>(player).unwrap().selected_slot, 1);
    }

    #[test]
    fn number_selection_moves_directly_and_ignores_empty_slots() {
        let mut inventory = inventory(10);
        let mut dial = ItemDial::default();
        dial.sync_inventory(&inventory);
        dial.scroll_remainder = 0.8;
        dial.select_slot(&mut inventory, 9);
        assert_eq!(inventory.selected_slot, 9);
        assert_eq!(dial.target, 9.0);
        assert_eq!(dial.scroll_remainder, 0.0);
        dial.animate(0.1);
        let quick_distance = (dial.position - dial.target).abs();

        dial.position = 0.0;
        dial.quick_snap = false;
        dial.animate(0.1);
        assert!(quick_distance < (dial.position - dial.target).abs());

        dial.select_slot(&mut inventory, 10);
        assert_eq!(inventory.selected_slot, 9);
        inventory.items.clear();
        inventory.selected_slot = 0;
        dial.sync_inventory(&inventory);
        dial.select_slot(&mut inventory, 0);
        assert_eq!(dial.target, 0.0);
        assert_eq!(inventory.selected_slot, 0);
    }

    #[test]
    fn snapping_is_frame_rate_independent() {
        let inventory = inventory(5);
        let mut at_30_fps = ItemDial::default();
        at_30_fps.sync_inventory(&inventory);
        at_30_fps.target = 2.0;
        let mut at_120_fps = ItemDial::default();
        at_120_fps.sync_inventory(&inventory);
        at_120_fps.target = 2.0;
        for _ in 0..3 {
            at_30_fps.animate(1.0 / 30.0);
        }
        for _ in 0..12 {
            at_120_fps.animate(1.0 / 120.0);
        }
        assert!((at_30_fps.position - at_120_fps.position).abs() < 0.0001);
    }

    #[test]
    fn removing_items_resets_animation_and_empty_inventory_is_safe() {
        let mut inventory = inventory(3);
        let mut dial = ItemDial::default();
        dial.sync_inventory(&inventory);
        dial.scroll(&mut inventory, 2.0);
        inventory.remove_item(inventory.items[2]);
        dial.sync_inventory(&inventory);
        assert_eq!(dial.position, inventory.selected_slot as f32);
        inventory.items.clear();
        inventory.selected_slot = 0;
        dial.sync_inventory(&inventory);
        dial.scroll(&mut inventory, 10.0);
        dial.animate(0.1);
        assert_eq!(dial.position, 0.0);
    }
}
