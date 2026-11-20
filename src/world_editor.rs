mod palette;

use std::collections::{HashMap, HashSet};

use bevy::{
    core_pipeline::{Core2d, Core2dSystems},
    prelude::*,
    render::RenderApp,
    window::PrimaryWindow,
};
use bevy_inspector_egui::bevy_egui::{
    EguiContexts, EguiPrimaryContextPass, egui, render::egui_pass,
};

use crate::{
    player::{Player, player_camera::PlayerCamera},
    tile_entities::{SimulationTileEntity, TilePos},
    world_control::{tile_to_world, world_to_int_tile},
    world_generation::{
        CHUNK_SIZE, PhysicalWorld, TileType, WorldGenerationMode, WorldGenerationSet,
        templates::{
            REGION_SIZE, TEMPLATE_RADIUS, TemplateCell, TemplateProp, TemplateTile, WorldTemplate,
            WorldTemplates, check_sprite_file,
        },
        world_is_ready,
    },
    world_rendering::{
        DirtyFoliageUpdate, DirtyTileUpdate, TILE_SIZE, TileRenderingMode,
        tile_selection::dirty_tile_message_monitor,
    },
};
use palette::{BIOMES, Brush, GROUNDS, PROPS, biome_label};

pub struct WorldEditorPlugin;

impl Plugin for WorldEditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldEditor>()
            .add_systems(Startup, open_ocean_editor)
            .add_systems(
                PreUpdate,
                toggle_editor
                    .after(bevy::input::InputSystems)
                    .before(crate::player::player_ui::handle_item_dial_input)
                    .run_if(world_is_ready),
            )
            .add_systems(EguiPrimaryContextPass, show_editor)
            .add_systems(
                Update,
                (sync_preview, draw_footprint)
                    .chain()
                    .after(WorldGenerationSet)
                    .before(dirty_tile_message_monitor),
            );
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            // Egui 0.40 only orders this pass after MainPass. Scene effects
            // swap view targets and need to finish before the UI composites.
            render.configure_sets(Core2d, Core2dSystems::PostProcess.before(egui_pass));
        }
    }
}

#[derive(Resource, Default)]
pub struct WorldEditor {
    active: bool,
    keyboard_captured: bool,
    draft: WorldTemplate,
    selected: Option<String>,
    origin: Option<IVec2>,
    picking_origin: bool,
    waiting_for_release: bool,
    brush: Brush,
    sprite_path: String,
    cursor: Option<IVec2>,
    last_stroke: Option<(IVec2, bool)>,
    refresh_preview: bool,
    blocked_tiles: usize,
    status: Option<Result<String, String>>,
}

impl WorldEditor {
    pub fn captures_keyboard(&self) -> bool {
        self.active && self.keyboard_captured
    }

    fn load_draft(&mut self, saved: Option<&WorldTemplate>) {
        self.draft = saved.cloned().unwrap_or_default();
        self.selected = saved.map(|template| template.name.clone());
        self.refresh_preview = true;
        self.status = None;
    }

    fn saved_template<'a>(&self, templates: &'a WorldTemplates) -> Option<&'a WorldTemplate> {
        templates
            .saved
            .iter()
            .find(|template| Some(&template.name) == self.selected.as_ref())
    }

    fn paint(&mut self, offset: IVec2, erase: bool) -> Result<(), String> {
        let offset = offset.to_array();
        if offset
            .iter()
            .any(|axis| !(-TEMPLATE_RADIUS..=TEMPLATE_RADIUS).contains(axis))
        {
            return Ok(());
        }
        let existing = self
            .draft
            .tiles
            .iter()
            .position(|tile| tile.offset == offset);
        let original = existing
            .map(|index| self.draft.tiles[index].cell.clone())
            .unwrap_or_default();
        let mut cell = original.clone();
        match self.brush {
            Brush::Ground(ground) => cell.ground = (!erase).then_some(ground),
            Brush::Water => cell.water = !erase,
            Brush::Foliage(foliage) => {
                cell.prop = (!erase).then_some(TemplateProp::Foliage(foliage))
            }
            Brush::ClearFoliage => cell.prop = (!erase).then_some(TemplateProp::Clear),
            Brush::Sprite | Brush::SubmergedSprite if erase => cell.prop = None,
            Brush::Sprite | Brush::SubmergedSprite => {
                let path = self.sprite_path.trim();
                let prop = if self.brush == Brush::SubmergedSprite {
                    TemplateProp::SubmergedSprite(path.to_owned())
                } else {
                    TemplateProp::Sprite(path.to_owned())
                };
                if cell.prop.as_ref() != Some(&prop) {
                    check_sprite_file(path)?;
                    cell.prop = Some(prop);
                }
            }
        }
        if cell == original {
            return Ok(());
        }
        match existing {
            Some(index) if cell.is_empty() => {
                self.draft.tiles.remove(index);
            }
            Some(index) => self.draft.tiles[index].cell = cell,
            None => self.draft.tiles.push(TemplateTile { offset, cell }),
        }
        self.refresh_preview = true;
        self.status = None;
        Ok(())
    }
}

pub fn gameplay_actions_enabled(editor: Option<Res<WorldEditor>>) -> bool {
    editor.is_none_or(|editor| !editor.active)
}

pub fn gameplay_keyboard_available(editor: Option<Res<WorldEditor>>) -> bool {
    editor.is_none_or(|editor| !editor.captures_keyboard())
}

fn open_ocean_editor(mode: Res<WorldGenerationMode>, mut editor: ResMut<WorldEditor>) {
    if *mode == WorldGenerationMode::Ocean {
        editor.active = true;
        editor.origin = Some(IVec2::ZERO);
        editor.brush = Brush::Sprite;
    }
}

fn toggle_editor(
    keys: Res<ButtonInput<KeyCode>>,
    mut editor: ResMut<WorldEditor>,
    player: Query<&Transform, With<Player>>,
) {
    if !keys.just_pressed(KeyCode::F5) {
        return;
    }
    editor.active = !editor.active;
    editor.refresh_preview = true;
    editor.cursor = None;
    editor.last_stroke = None;
    editor.keyboard_captured = false;
    editor.picking_origin = false;
    editor.waiting_for_release = false;
    if editor.active && editor.origin.is_none() {
        editor.origin = player
            .single()
            .ok()
            .map(|player| world_to_int_tile(player.translation.xy()));
    }
}

fn show_editor(
    mut contexts: EguiContexts,
    mut editor: ResMut<WorldEditor>,
    mut templates: ResMut<WorldTemplates>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    projection: Res<TileRenderingMode>,
) {
    if !editor.active {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    egui::Window::new("World editor")
        .default_pos([16.0, 86.0])
        .default_width(310.0)
        .default_height(274.0)
        .collapsible(false)
        .vscroll(true)
        .show(ctx, |ui| editor_panel(ui, &mut editor, &mut templates));
    editor.keyboard_captured = ctx.egui_wants_keyboard_input();
    editor.cursor = None;
    if ctx.egui_wants_pointer_input() || ctx.is_pointer_over_egui() {
        editor.last_stroke = None;
        return;
    }
    let (Ok(window), Ok((camera, camera_transform))) = (windows.single(), cameras.single()) else {
        return;
    };
    let Some(position) = window.cursor_position() else {
        editor.last_stroke = None;
        return;
    };
    let project = |position| {
        let point = camera
            .viewport_to_world_2d(camera_transform, position)
            .ok()?;
        Some(world_to_int_tile(Vec2::new(
            point.x,
            point.y / projection.vertical_scale(),
        )))
    };
    let Some(tile) = project(position) else {
        return;
    };
    editor.cursor = Some(tile);
    let egui_to_window = ctx.pixels_per_point() / window.scale_factor();
    process_stroke(ctx, &mut editor, tile, |pos| {
        project(Vec2::new(pos.x, pos.y) * egui_to_window)
    });
}

fn editor_panel(ui: &mut egui::Ui, editor: &mut WorldEditor, templates: &mut WorldTemplates) {
    ui.visuals_mut().weak_text_color = Some(egui::Color32::from_gray(160));
    let saved = editor.saved_template(templates);
    let has_unsaved_changes = match saved {
        Some(saved) => editor.draft != *saved,
        None => editor.draft != WorldTemplate::default(),
    };
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!has_unsaved_changes, |ui| {
            egui::ComboBox::from_id_salt("saved_templates")
                .width(205.0)
                .selected_text(editor.selected.as_deref().unwrap_or("New template"))
                .show_ui(ui, |ui| {
                    for template in &templates.saved {
                        let selected = Some(&template.name) == editor.selected.as_ref();
                        if ui.selectable_label(selected, &template.name).clicked() {
                            editor.load_draft(Some(template));
                        }
                    }
                });
            if ui.button("New").clicked() {
                editor.load_draft(None);
            }
        });
    });
    ui.add(
        egui::TextEdit::singleline(&mut editor.draft.name)
            .hint_text("Template name")
            .desired_width(300.0),
    );

    ui.separator();
    ui.horizontal(|ui| {
        if ui
            .selectable_label(editor.picking_origin, "Pick origin")
            .clicked()
        {
            editor.picking_origin = !editor.picking_origin;
        }
        if let Some(origin) = editor.origin {
            ui.label(format!("({}, {})", origin.x, origin.y));
        }
        ui.weak(format!("{} tiles", editor.draft.tiles.len()));
    });
    egui::ComboBox::from_id_salt("tile_brush")
        .width(240.0)
        .selected_text(editor.brush.label())
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut editor.brush, Brush::Water, Brush::Water.label());
            ui.separator();
            ui.strong("Ground");
            for brush in GROUNDS {
                ui.selectable_value(&mut editor.brush, brush, brush.label());
            }
            ui.separator();
            ui.strong("Props");
            for brush in PROPS {
                ui.selectable_value(&mut editor.brush, brush, brush.label());
            }
        });
    if matches!(editor.brush, Brush::Sprite | Brush::SubmergedSprite) {
        ui.add(
            egui::TextEdit::singleline(&mut editor.sprite_path)
                .hint_text("textures/my_prop.png")
                .desired_width(300.0),
        );
        ui.weak("PNG path relative to assets/");
    }
    ui.weak(if editor.picking_origin {
        "Click a world tile to move the origin."
    } else {
        "Left drag paints · Right drag erases the brush layer"
    });
    if editor.blocked_tiles > 0 {
        ui.colored_label(
            egui::Color32::LIGHT_RED,
            format!("{} edits on blocked tiles", editor.blocked_tiles),
        );
    }

    ui.separator();
    ui.strong("Natural generation");
    egui::ComboBox::from_id_salt("spawn_biome")
        .width(170.0)
        .selected_text(biome_label(editor.draft.biome))
        .show_ui(ui, |ui| {
            for biome in BIOMES {
                ui.selectable_value(&mut editor.draft.biome, biome, biome_label(biome));
            }
        });
    ui.add(
        egui::Slider::new(&mut editor.draft.chance_percent, 0..=100)
            .suffix("%")
            .text("Spawn chance"),
    );
    ui.weak(format!(
        "Per {REGION_SIZE} × {REGION_SIZE} tiles · 0% disables spawning"
    ));
    ui.horizontal(|ui| {
        let can_save =
            has_unsaved_changes && !editor.draft.tiles.is_empty() && templates.load_error.is_none();
        if ui
            .add_enabled(can_save, egui::Button::new("Save template"))
            .clicked()
        {
            match templates.save(editor.draft.clone(), editor.selected.as_deref()) {
                Ok(name) => {
                    let saved = templates
                        .saved
                        .iter()
                        .find(|template| template.name == name);
                    editor.load_draft(saved);
                    editor.status =
                        Some(Ok(format!("Saved {name}. Generation uses it next launch.")));
                }
                Err(error) => editor.status = Some(Err(error)),
            }
        }
        if ui
            .add_enabled(has_unsaved_changes, egui::Button::new("Discard changes"))
            .clicked()
        {
            editor.load_draft(editor.saved_template(templates));
        }
    });
    if let Some(error) = &templates.load_error {
        ui.colored_label(egui::Color32::LIGHT_RED, error);
    } else if let Some(status) = &editor.status {
        match status {
            Ok(message) => {
                ui.colored_label(egui::Color32::LIGHT_GREEN, message);
            }
            Err(message) => {
                ui.colored_label(egui::Color32::LIGHT_RED, message);
            }
        }
    }
    ui.weak("F5 closes the preview");
}

fn process_stroke(
    ctx: &egui::Context,
    editor: &mut WorldEditor,
    tile: IVec2,
    project: impl Fn(egui::Pos2) -> Option<IVec2>,
) {
    let (erase, held, pressed) = ctx.input(|input| {
        let pointer = &input.pointer;
        let erase = pointer.secondary_down() || pointer.secondary_pressed();
        let button = if erase {
            egui::PointerButton::Secondary
        } else {
            egui::PointerButton::Primary
        };
        let pressed = input.events.iter().rev().find_map(|event| match event {
            egui::Event::PointerButton {
                pos,
                button: pressed,
                pressed: true,
                ..
            } if *pressed == button => Some(*pos),
            _ => None,
        });
        (erase, pointer.button_down(button), pressed)
    });
    if editor.waiting_for_release {
        editor.waiting_for_release = held;
        return;
    }
    if pressed.is_some_and(|pos| {
        ctx.layer_id_at(pos)
            .is_some_and(|layer| layer.order != egui::Order::Background)
    }) {
        editor.waiting_for_release = held;
        editor.last_stroke = None;
        return;
    }
    let pressed_tile = pressed.and_then(project);
    if editor.picking_origin {
        if let Some(pressed_tile) = pressed_tile.filter(|_| !erase) {
            editor.origin = Some(pressed_tile);
            editor.picking_origin = false;
            editor.refresh_preview = true;
            editor.waiting_for_release = held;
        }
        editor.last_stroke = None;
        return;
    }
    let Some(origin) = editor.origin else {
        return;
    };
    if !held && pressed_tile.is_none() {
        editor.last_stroke = None;
        return;
    }
    let offset = tile - origin;
    if offset.abs().max_element() > TEMPLATE_RADIUS {
        editor.last_stroke = None;
        return;
    }
    let start = pressed_tile
        .map(|tile| tile - origin)
        .filter(|start| start.abs().max_element() <= TEMPLATE_RADIUS)
        .or_else(|| {
            editor
                .last_stroke
                .filter(|(_, was_erasing)| *was_erasing == erase)
                .map(|(previous, _)| previous)
        })
        .unwrap_or(offset);
    let steps = (offset - start).abs().max_element().max(1);
    for step in 0..=steps {
        let point = start
            .as_vec2()
            .lerp(offset.as_vec2(), step as f32 / steps as f32)
            .round()
            .as_ivec2();
        if let Err(error) = editor.paint(point, erase) {
            editor.status = Some(Err(error));
            break;
        }
    }
    editor.last_stroke = held.then_some((offset, erase));
}

fn sync_preview(
    mut editor: ResMut<WorldEditor>,
    mut world: ResMut<PhysicalWorld>,
    entities: Query<&TilePos, With<SimulationTileEntity>>,
    mut ground: MessageWriter<DirtyTileUpdate>,
    mut props: MessageWriter<DirtyFoliageUpdate>,
) {
    if !std::mem::take(&mut editor.refresh_preview) {
        return;
    }
    let mut next = HashMap::new();
    let mut blocked = 0;
    if let Some(origin) = editor
        .origin
        .filter(|_| editor.active && !editor.draft.tiles.is_empty())
    {
        let positions: HashSet<_> = editor
            .draft
            .tiles
            .iter()
            .map(|tile| origin + IVec2::from_array(tile.offset))
            .collect();
        let occupied: HashSet<_> = entities
            .iter()
            .map(|pos| pos.0)
            .filter(|pos| positions.contains(pos))
            .collect();
        for tile in &editor.draft.tiles {
            let position = origin + IVec2::from_array(tile.offset);
            if occupied.contains(&position)
                || world.has_template_at(position)
                || !world
                    .base_tile(position)
                    .is_some_and(|kind| kind != TileType::Water || world.is_ocean_canvas())
            {
                blocked += 1;
            } else {
                next.insert(position, tile.cell.clone());
            }
        }
    }
    editor.blocked_tiles = blocked;
    let affected: HashSet<_> = world
        .template_preview
        .keys()
        .chain(next.keys())
        .copied()
        .collect();
    let mut water_changes = HashSet::new();
    for position in affected {
        let old = world.template_preview.get(&position);
        let new = next.get(&position);
        let was_painted = old.is_some_and(|cell| cell.water);
        let is_painted = new.is_some_and(|cell| cell.water);
        let surface_is_water = |cell: Option<&TemplateCell>| {
            cell.and_then(|cell| cell.surface())
                .or_else(|| world.base_tile(position))
                == Some(TileType::Water)
        };
        let water_changed =
            was_painted != is_painted || surface_is_water(old) != surface_is_water(new);
        if water_changed {
            water_changes.insert(position.div_euclid(IVec2::splat(CHUNK_SIZE as i32)));
        }
        if water_changed || old.and_then(|cell| cell.ground) != new.and_then(|cell| cell.ground) {
            ground.write(DirtyTileUpdate(position));
        }
        let old_prop = old
            .filter(|cell| cell.affects_prop())
            .map(|cell| cell.prop.as_ref());
        let new_prop = new
            .filter(|cell| cell.affects_prop())
            .map(|cell| cell.prop.as_ref());
        if old_prop != new_prop
            || (water_changed
                && matches!(new_prop.flatten(), Some(TemplateProp::SubmergedSprite(_))))
        {
            props.write(DirtyFoliageUpdate(position));
        }
    }
    world.template_preview = next;
    for chunk in water_changes {
        world.invalidate_water_flow(chunk);
    }
}

fn draw_footprint(
    editor: Res<WorldEditor>,
    world: Res<PhysicalWorld>,
    projection: Res<TileRenderingMode>,
    mut gizmos: Gizmos,
) {
    let Some(origin) = editor.origin.filter(|_| editor.active) else {
        return;
    };
    let scale = Vec2::new(1.0, projection.vertical_scale());
    let size = scale * TILE_SIZE;
    for tile in &editor.draft.tiles {
        let position = origin + IVec2::from_array(tile.offset);
        let color = if world.template_preview.contains_key(&position) {
            Color::srgba(0.35, 0.85, 0.76, 0.55)
        } else {
            Color::srgba(1.0, 0.35, 0.35, 0.8)
        };
        gizmos.rect_2d(
            Isometry2d::from_translation(tile_to_world(position) * scale),
            size - Vec2::splat(1.0),
            color,
        );
    }
    let origin_center = tile_to_world(origin) * scale;
    let gold = Color::srgb(1.0, 0.8, 0.38);
    gizmos.cross_2d(Isometry2d::from_translation(origin_center), 5.0, gold);
    if let Some(cursor) = editor.cursor {
        let in_bounds =
            editor.picking_origin || (cursor - origin).abs().max_element() <= TEMPLATE_RADIUS;
        let color = if in_bounds {
            gold
        } else {
            Color::srgb(1.0, 0.35, 0.35)
        };
        gizmos.rect_2d(
            Isometry2d::from_translation(tile_to_world(cursor) * scale),
            size,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk, FoliageType, TileType};

    #[test]
    fn editor_overlay_waits_for_scene_post_processing() {
        use bevy::{
            app::SubApp,
            ecs::{
                schedule::{Schedules, SystemSet},
                system::{IntoSystem, System},
            },
            shader::Shader,
        };
        use bevy_inspector_egui::bevy_egui::EguiPlugin;

        let mut app = App::new();
        app.add_plugins(AssetPlugin::default())
            .init_asset::<Shader>();
        let mut render = SubApp::new();
        render.add_schedule(Core2d::base_schedule());
        app.insert_sub_app(RenderApp, render);
        app.add_plugins((EguiPlugin::default(), WorldEditorPlugin));

        let schedules = app.sub_app(RenderApp).world().resource::<Schedules>();
        let graph = schedules.get(Core2d).unwrap().graph();
        let post_process = graph
            .system_sets
            .get_key(Core2dSystems::PostProcess.intern())
            .unwrap();
        let pass_set = IntoSystem::into_system(egui_pass).default_system_sets()[0];
        let overlay = graph.system_sets.get_key(pass_set).unwrap();
        let dependencies = graph.dependency().graph();

        let mut pending = vec![post_process.into()];
        let mut visited = HashSet::new();
        while let Some(node) = pending.pop() {
            if visited.insert(node) {
                pending.extend(dependencies.neighbors(node));
            }
        }
        assert!(
            visited.contains(&overlay.into()),
            "scene effects can race the editor pass"
        );
    }

    #[test]
    fn ocean_world_opens_a_blank_canvas_and_previews_over_water() {
        use crate::{
            daycycle::DayCycle,
            noise::NoisePlugin,
            world_generation::{
                GeneratedChunkEntities, MIN_ELEVATION, WORLD_SIZE_TILES, WorldGenerationPlugin,
                WorldGenerationProgress,
            },
        };

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            NoisePlugin,
            WorldGenerationPlugin,
        ))
        .insert_resource(WorldGenerationMode::from_args(["game", "--ocean-world"]))
        .init_resource::<DayCycle>()
        .init_resource::<WorldEditor>()
        .add_message::<DirtyTileUpdate>()
        .add_message::<DirtyFoliageUpdate>()
        .add_systems(Startup, open_ocean_editor)
        .add_systems(Update, sync_preview.after(WorldGenerationSet));
        app.update();
        let world = app.world().resource::<PhysicalWorld>();
        let edge = IVec2::splat(WORLD_SIZE_TILES / 2);
        assert!(app.world().resource::<WorldGenerationProgress>().is_ready());
        assert!(app.world().resource::<WorldEditor>().active);
        assert!(
            app.world()
                .resource::<GeneratedChunkEntities>()
                .entities
                .is_empty()
        );
        assert!(world.iter_chunks().is_empty());
        assert_eq!(world.get_tile(edge - IVec2::ONE), Some(TileType::Water));
        assert_eq!(world.get_biome(-edge), Some(BiomeType::Ocean));
        assert_eq!(world.get_elevation(-edge), Some(MIN_ELEVATION));
        assert_eq!(world.get_tile(edge), None);
        assert_eq!(world.get_tile(-edge - IVec2::X), None);
        let revision = world.water_flow_revision();

        let sprite = "textures/marker.png";
        {
            let mut editor = app.world_mut().resource_mut::<WorldEditor>();
            editor.draft.tiles = vec![
                TemplateTile {
                    offset: [0, 0],
                    cell: TemplateCell {
                        ground: None,
                        prop: Some(TemplateProp::Sprite(sprite.into())),
                        water: false,
                    },
                },
                TemplateTile {
                    offset: [-1, 0],
                    cell: TemplateCell {
                        ground: Some(TileType::Stone),
                        prop: None,
                        water: false,
                    },
                },
            ];
            editor.refresh_preview = true;
        }
        app.update();
        let world = app.world().resource::<PhysicalWorld>();
        assert_eq!(world.get_template_sprite(IVec2::ZERO), Some(sprite));
        assert_eq!(world.get_tile(IVec2::ZERO), Some(TileType::Water));
        assert_eq!(world.get_tile(IVec2::NEG_X), Some(TileType::Stone));
        assert_eq!(world.get_water_flow(IVec2::NEG_X), None);
        assert_ne!(world.water_flow_revision(), revision);
        let revision = world.water_flow_revision();

        {
            let mut editor = app.world_mut().resource_mut::<WorldEditor>();
            editor.active = false;
            editor.refresh_preview = true;
        }
        app.update();
        let world = app.world().resource::<PhysicalWorld>();
        assert_eq!(world.get_template_sprite(IVec2::ZERO), None);
        assert_eq!(world.get_tile(IVec2::NEG_X), Some(TileType::Water));
        assert_ne!(world.water_flow_revision(), revision);
        assert!(world.iter_chunks().is_empty());
    }

    #[test]
    fn press_and_release_in_one_frame_still_paints_the_whole_stroke() {
        let mut editor = WorldEditor {
            origin: Some(IVec2::ZERO),
            ..default()
        };
        let button = |x, pressed| egui::Event::PointerButton {
            pos: egui::pos2(x, 0.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let context = egui::Context::default();
        let _ = context.run_ui(
            egui::RawInput {
                events: vec![button(0.0, true), button(3.0, false)],
                ..default()
            },
            |ui| {
                process_stroke(ui.ctx(), &mut editor, IVec2::new(3, 0), |point| {
                    Some(IVec2::new(point.x as i32, 0))
                });
            },
        );
        let offsets: Vec<_> = editor.draft.tiles.iter().map(|tile| tile.offset).collect();
        assert_eq!(offsets, [[0, 0], [1, 0], [2, 0], [3, 0]]);
    }

    #[test]
    fn closing_editor_restores_the_original_ground_and_props() {
        let mut app = App::new();
        app.init_resource::<PhysicalWorld>()
            .init_resource::<WorldEditor>()
            .add_message::<DirtyTileUpdate>()
            .add_message::<DirtyFoliageUpdate>()
            .add_systems(Update, sync_preview);
        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .insert_chunk(
                IVec2::ZERO,
                Chunk {
                    elevation: [[4; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[Some(FoliageType::TallGrass); CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                },
            );
        {
            let mut editor = app.world_mut().resource_mut::<WorldEditor>();
            editor.active = true;
            editor.origin = Some(IVec2::ZERO);
            editor.paint(IVec2::ZERO, false).unwrap();
            editor.brush = Brush::Foliage(FoliageType::OakTree);
            editor.paint(IVec2::ZERO, false).unwrap();
            editor.brush = Brush::Ground(TileType::Stone);
            editor.paint(IVec2::ZERO, true).unwrap();
            assert_eq!(
                editor.draft.tiles[0].cell.foliage(),
                Some(FoliageType::OakTree)
            );
            editor.paint(IVec2::ZERO, false).unwrap();
        }
        app.update();
        let world = app.world().resource::<PhysicalWorld>();
        assert_eq!(world.get_tile(IVec2::ZERO), Some(TileType::Stone));
        assert_eq!(world.base_tile(IVec2::ZERO), Some(TileType::Grass));
        assert_eq!(world.get_foliage(IVec2::ZERO), Some(FoliageType::OakTree));
        assert!(!world.has_template_at(IVec2::ZERO));
        {
            let mut editor = app.world_mut().resource_mut::<WorldEditor>();
            editor.brush = Brush::Water;
            editor.paint(IVec2::ZERO, false).unwrap();
            editor.paint(IVec2::X, false).unwrap();
        }
        app.update();
        let world = app.world().resource::<PhysicalWorld>();
        assert_eq!(world.get_tile(IVec2::ZERO), Some(TileType::Water));
        assert_eq!(world.get_ground_tile(IVec2::ZERO), Some(TileType::Stone));
        assert_eq!(world.get_foliage(IVec2::ZERO), Some(FoliageType::OakTree));
        assert_eq!(world.get_ground_tile(IVec2::X), Some(TileType::Grass));
        assert_eq!(world.get_foliage(IVec2::X), Some(FoliageType::TallGrass));

        {
            let mut editor = app.world_mut().resource_mut::<WorldEditor>();
            editor.paint(IVec2::ZERO, true).unwrap();
            editor.paint(IVec2::X, true).unwrap();
        }
        app.update();
        let world = app.world().resource::<PhysicalWorld>();
        assert_eq!(world.get_tile(IVec2::ZERO), Some(TileType::Stone));
        assert_eq!(world.get_foliage(IVec2::ZERO), Some(FoliageType::OakTree));
        assert_eq!(world.get_tile(IVec2::X), Some(TileType::Grass));
        {
            let mut editor = app.world_mut().resource_mut::<WorldEditor>();
            editor.active = false;
            editor.refresh_preview = true;
        }
        app.update();
        let world = app.world().resource::<PhysicalWorld>();
        assert_eq!(world.get_tile(IVec2::ZERO), Some(TileType::Grass));
        assert_eq!(world.get_foliage(IVec2::ZERO), Some(FoliageType::TallGrass));
        assert_eq!(app.world().resource::<WorldEditor>().draft.tiles.len(), 1);
    }
}
