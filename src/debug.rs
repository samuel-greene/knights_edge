use std::collections::HashSet;

use bevy::{
    asset::RenderAssetUsages,
    dev_tools::fps_overlay::*,
    post_process::effect_stack::Vignette,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};

use crate::{
    graphics::animations::FacingDirection,
    player::player_camera::VIGNETTE_INTENSITY,
    world_control::{TILE_SIZE, world_to_chunk, world_to_int_tile, world_to_tile},
    world_generation::{
        BiomeType, CHUNK_SIZE, Chunk, GenerationPhase, PhysicalWorld, WORLD_CHUNKS_PER_AXIS,
        WORLD_MAX_CHUNK, WORLD_MIN_CHUNK, WorldGenerationMode, WorldGenerationProgress,
        WorldGenerationSet,
    },
    world_rendering::{RenderWorld, TileRenderingMode, YSort, YSortOffset, systems::y_sort_pivot},
};

const WORLD_DEBUG_MAP_SIZE: u32 = WORLD_CHUNKS_PER_AXIS as u32;
const DEBUG_PANEL_BACKGROUND: Color = Color::srgba(0.02, 0.02, 0.04, 0.72);
// Adjacent levels use contrasting colors, including below sea level.
const HEIGHT_OUTLINE_COLORS: [Color; 6] = [
    Color::srgb(0.1, 0.9, 1.0),
    Color::srgb(1.0, 0.55, 0.1),
    Color::srgb(0.7, 0.35, 1.0),
    Color::srgb(0.55, 1.0, 0.15),
    Color::srgb(1.0, 0.2, 0.6),
    Color::srgb(1.0, 0.95, 0.2),
];

#[derive(Default, Reflect, GizmoConfigGroup)]
struct ZLayerGizmos;

#[derive(Default, Reflect, GizmoConfigGroup)]
struct TerrainHeightGizmos;

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FpsOverlayPlugin {
            config: FpsOverlayConfig {
                text_config: TextFont {
                    font_size: FontSize::Px(16.0),
                    font: default(),
                    font_smoothing: FontSmoothing::AntiAliased,
                    ..default()
                },
                text_color: Color::srgb(0.0, 1.0, 0.0),
                refresh_interval: core::time::Duration::from_millis(300),
                enabled: false,
                frame_time_graph_config: FrameTimeGraphConfig {
                    enabled: false,
                    min_fps: 60.0,
                    target_fps: 120.0,
                },
            },
        })
        .insert_resource(DisplayMode::Normal)
        .init_resource::<DeveloperView>()
        .init_gizmo_group::<ZLayerGizmos>()
        .init_gizmo_group::<TerrainHeightGizmos>()
        .add_systems(
            Startup,
            (debug_init, setup_world_debug_map, configure_debug_gizmos),
        )
        .add_systems(PostStartup, style_fps_panel)
        .add_systems(
            PreUpdate,
            (switch_display_modes, creature_ai_clock_controls).chain()
                .after(bevy::input::InputSystems)
                .before(crate::player::player_ui::handle_item_dial_input),
        )
        .add_systems(
            Update,
            (
                debug_camera_view,
                update_debug_info,
                debug_generated_chunks,
                update_world_debug_map,
                debug_player_tile,
                debug_y_sort_pivots,
                debug_terrain_heights.after(crate::player::player_camera::update_camera),
                debug_creature_paths,
            )
                .chain()
                .after(WorldGenerationSet)
                .after(crate::world_rendering::systems::y_sort_system),
        );
    }
}

#[derive(Resource)]
pub(crate) enum DisplayMode {
    Normal,
    Debug,
    Developer,
}

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
enum DeveloperView {
    #[default]
    WorldGeneration,
    ZLayers,
    Heights,
    CreatureAi,
}

#[derive(Component)]
struct DebugFpsPanel;

fn show_world_map(
    mode: &DisplayMode,
    view: DeveloperView,
    generation: &WorldGenerationProgress,
) -> bool {
    if matches!(mode, DisplayMode::Developer) {
        view == DeveloperView::WorldGeneration
    } else {
        !generation.is_ready()
    }
}

fn configure_debug_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<ZLayerGizmos>();
    config.line.width = 3.0;
    let (config, _) = store.config_mut::<TerrainHeightGizmos>();
    config.line.width = 2.0;
}

fn style_fps_panel(mut commands: Commands, mut roots: Query<(Entity, &GlobalZIndex, &mut Node)>) {
    for (entity, z_index, mut node) in &mut roots {
        if z_index.0 != FPS_OVERLAY_ZINDEX {
            continue;
        }
        node.top = px(12.0);
        node.left = px(12.0);
        node.padding = UiRect::all(px(8.0));
        commands.entity(entity).insert((
            DebugFpsPanel,
            BackgroundColor(DEBUG_PANEL_BACKGROUND),
            Visibility::Hidden,
        ));
    }
}

#[derive(Component)]
pub struct DebugInfoText;

#[derive(Component)]
struct WorldDebugMapUi;

#[derive(Component)]
struct WorldDebugMapProgressText;

#[derive(Resource)]
struct WorldDebugMapData {
    mode: WorldGenerationMode,
    image_handle: Handle<Image>,
    generated_chunks: usize,
    rendered_chunks: HashSet<IVec2>,
    player_chunk: Option<IVec2>,
}

fn switch_display_modes(
    mut display_mode: ResMut<DisplayMode>,
    mut fps_overlay: ResMut<FpsOverlayConfig>,
    mut vignettes: Query<&mut Vignette>,
    mut debug_text_vis: Single<&mut Visibility, With<DebugInfoText>>,
    mut debug_map_vis: Query<&mut Visibility, (With<WorldDebugMapUi>, Without<DebugInfoText>)>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    generation: Res<WorldGenerationProgress>,
    mut view: ResMut<DeveloperView>,
    mut fps_panel: Query<
        &mut Visibility,
        (
            With<DebugFpsPanel>,
            Without<WorldDebugMapUi>,
            Without<DebugInfoText>,
        ),
    >,
) {
    // F1 returns to normal; F2 and F3 progressively enable more diagnostics.
    if keyboard_input.just_pressed(KeyCode::F1) {
        *display_mode = DisplayMode::Normal;
        fps_overlay.enabled = false;
        fps_overlay.frame_time_graph_config.enabled = false;
        vignettes
            .iter_mut()
            .for_each(|mut v| v.intensity = VIGNETTE_INTENSITY);

        **debug_text_vis = Visibility::Hidden;
    } else if keyboard_input.just_pressed(KeyCode::F2) {
        *display_mode = DisplayMode::Debug;
        fps_overlay.enabled = true;
        fps_overlay.frame_time_graph_config.enabled = false;
        vignettes
            .iter_mut()
            .for_each(|mut v| v.intensity = VIGNETTE_INTENSITY);

        **debug_text_vis = Visibility::Inherited;
    } else if keyboard_input.just_pressed(KeyCode::F3) {
        *display_mode = DisplayMode::Developer;
        fps_overlay.enabled = true;
        fps_overlay.frame_time_graph_config.enabled = true;
        vignettes.iter_mut().for_each(|mut v| v.intensity = 0.0);

        **debug_text_vis = Visibility::Inherited;
    }
    if matches!(*display_mode, DisplayMode::Developer) {
        if keyboard_input.any_just_pressed([KeyCode::Digit1, KeyCode::Numpad1]) {
            *view = DeveloperView::WorldGeneration;
        } else if keyboard_input.any_just_pressed([KeyCode::Digit2, KeyCode::Numpad2]) {
            *view = DeveloperView::ZLayers;
        } else if keyboard_input.any_just_pressed([KeyCode::Digit3, KeyCode::Numpad3]) {
            *view = DeveloperView::Heights;
        } else if keyboard_input.any_just_pressed([KeyCode::Digit4, KeyCode::Numpad4]) {
            *view = DeveloperView::CreatureAi;
        }
    }
    for mut visibility in &mut fps_panel {
        let next = if matches!(*display_mode, DisplayMode::Normal) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != next {
            *visibility = next;
        }
    }
    let show_map = show_world_map(&display_mode, *view, &generation);
    for mut visibility in &mut debug_map_vis {
        let next = if show_map {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != next {
            *visibility = next;
        }
    }
}

fn debug_init(mut commands: Commands) {
    commands.spawn((
        Text::new("Debug Menu Not Updating"),
        TextLayout {
            justify: Justify::Left,
            ..default()
        },
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(Color::WHITE),
        BackgroundColor(DEBUG_PANEL_BACKGROUND),
        GlobalZIndex(FPS_OVERLAY_ZINDEX - 1),
        // Keep the diagnostic list below the shared FPS text and graph.
        Node {
            position_type: PositionType::Absolute,
            top: px(100.),
            left: px(12.),
            max_width: px(420.),
            padding: UiRect::all(px(8.0)),
            ..default()
        },
        Visibility::Hidden,
        DebugInfoText,
    ));
}

fn setup_world_debug_map(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mode: Option<Res<WorldGenerationMode>>,
) {
    let mode = mode.as_deref().copied().unwrap_or_default();
    let map_size = match mode {
        WorldGenerationMode::Archipelago | WorldGenerationMode::Ocean => WORLD_DEBUG_MAP_SIZE,
        WorldGenerationMode::Debug => mode.chunks_per_axis() as u32,
    };
    let size = Extent3d {
        width: map_size,
        height: map_size,
        depth_or_array_layers: 1,
    };
    let (initial_color, generated_chunks) = if mode == WorldGenerationMode::Ocean {
        (world_biome_color(BiomeType::Ocean), (map_size as usize).pow(2))
    } else {
        ([0, 0, 0, 255], 0)
    };
    let mut image = Image::new_fill(
        size,
        TextureDimension::D2,
        &initial_color,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    let image_handle = images.add(image);
    commands.insert_resource(WorldDebugMapData {
        mode,
        image_handle: image_handle.clone(),
        generated_chunks,
        rendered_chunks: HashSet::new(),
        player_chunk: None,
    });

    commands
        .spawn((
            Node {
                width: Val::Px(320.0),
                height: Val::Auto,
                position_type: PositionType::Absolute,
                bottom: px(20.0),
                left: px(20.0),
                padding: UiRect::all(px(8.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6.0),
                ..default()
            },
            BorderColor::all(Color::srgb(0.8, 0.8, 0.8)),
            BackgroundColor(Color::srgba(0.02, 0.02, 0.04, 0.88)),
            Visibility::Hidden,
            WorldDebugMapUi,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("WORLD BIOMES | bright: rendered, red: player\nBlue: ocean / tan: arid / green: temperate / white: tundra"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
            parent.spawn((
                Text::new("Preparing world..."),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                WorldDebugMapProgressText,
            ));
            parent.spawn((
                Node {
                    width: Val::Px(304.0),
                    height: Val::Px(304.0),
                    ..default()
                },
                ImageNode::new(image_handle),
            ));
        });
}

fn majority_chunk_biome(chunk: &Chunk) -> BiomeType {
    // Palette order is also the stable tie-breaker. Count all 64 tiles rather
    // than sampling a corner or the center of mixed-biome coastal chunks.
    const BIOMES: [BiomeType; 11] = [
        BiomeType::Ocean,
        BiomeType::Beach,
        BiomeType::ScorchedDesert,
        BiomeType::Desert,
        BiomeType::DryScrub,
        BiomeType::Tundra,
        BiomeType::Taiga,
        BiomeType::Plains,
        BiomeType::Forest,
        BiomeType::Snow,
        BiomeType::River,
    ];
    let mut counts = [0u8; BIOMES.len()];
    for biome in chunk.biome.iter().flatten() {
        let index = match biome {
            BiomeType::Ocean => 0,
            BiomeType::Beach => 1,
            BiomeType::ScorchedDesert => 2,
            BiomeType::Desert => 3,
            BiomeType::DryScrub => 4,
            BiomeType::Tundra => 5,
            BiomeType::Taiga => 6,
            BiomeType::Plains => 7,
            BiomeType::Forest => 8,
            BiomeType::Snow => 9,
            BiomeType::River => 10,
        };
        counts[index] += 1;
    }
    let mut majority = 0;
    for index in 1..BIOMES.len() {
        if counts[index] > counts[majority] {
            majority = index;
        }
    }
    BIOMES[majority]
}

fn world_biome_color(biome: BiomeType) -> [u8; 4] {
    match biome {
        BiomeType::Ocean => [25, 70, 120, 255],
        BiomeType::River => [52, 164, 195, 255],
        BiomeType::Beach => [224, 205, 148, 255],
        BiomeType::ScorchedDesert => [126, 102, 81, 255],
        BiomeType::Desert => [203, 164, 90, 255],
        BiomeType::DryScrub => [170, 137, 91, 255],
        BiomeType::Tundra => [103, 153, 142, 255],
        BiomeType::Taiga => [76, 128, 117, 255],
        BiomeType::Plains => [106, 173, 80, 255],
        BiomeType::Forest => [42, 113, 62, 255],
        BiomeType::Snow => [231, 242, 248, 255],
    }
}

fn world_debug_chunk_color(world: &PhysicalWorld, rendered: &RenderWorld, chunk: IVec2) -> [u8; 4] {
    let Some(data) = world.chunk(chunk) else {
        return [0, 0, 0, 255];
    };
    let mut color = world_biome_color(majority_chunk_biome(data));
    if rendered.is_rendered(chunk) {
        for channel in &mut color[..3] {
            *channel = channel.saturating_add(28);
        }
    }
    color
}

fn paint_world_debug_pixel(
    data: &mut [u8],
    chunk: IVec2,
    color: [u8; 4],
    mode: WorldGenerationMode,
) {
    if !(mode.minimum_chunk()..=mode.maximum_chunk()).contains(&chunk.x)
        || !(mode.minimum_chunk()..=mode.maximum_chunk()).contains(&chunk.y)
    {
        return;
    }
    let x = (chunk.x - mode.minimum_chunk()) as u32;
    let y = (mode.maximum_chunk() - chunk.y) as u32;
    let index = ((y * mode.chunks_per_axis() as u32 + x) * 4) as usize;
    data[index..index + 4].copy_from_slice(&color);
}

fn update_world_debug_map(
    display_mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    generation: Res<WorldGenerationProgress>,
    world: Res<PhysicalWorld>,
    render_world: Res<RenderWorld>,
    players: Query<&Transform, With<crate::player::Player>>,
    mut debug_map: ResMut<WorldDebugMapData>,
    mut progress_text: Single<&mut Text, With<WorldDebugMapProgressText>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !show_world_map(&display_mode, *view, &generation) {
        return;
    }
    let status = match generation.phase {
        GenerationPhase::Preparing => "Preparing world...".to_string(),
        GenerationPhase::Heights => format!(
            "Generating heights: {:.1}%\n{} / {} chunks",
            generation.prepared_chunks as f32 / generation.total_chunks.max(1) as f32 * 100.0,
            generation.prepared_chunks,
            generation.total_chunks
        ),
        GenerationPhase::Smoothing => "Limiting terrain slopes...".to_string(),
        GenerationPhase::Terrain => format!(
            "Generating terrain: {:.1}%\n{} / {} chunks",
            generation.generated_chunks as f32 / generation.total_chunks.max(1) as f32 * 100.0,
            generation.generated_chunks,
            generation.total_chunks
        ),
        GenerationPhase::Rivers => format!(
            "Carving waterways: {} / {}\nTerrain complete",
            generation.carved_rivers, generation.total_rivers
        ),
        GenerationPhase::WaterFlow => format!(
            "Generating water currents: {:.1}%\n{} / {} chunks",
            generation.flow_chunks as f32 / generation.total_chunks.max(1) as f32 * 100.0,
            generation.flow_chunks,
            generation.total_chunks
        ),
        GenerationPhase::Props => format!(
            "Placing world props: {:.1}%\n{} / {} chunks",
            generation.populated_chunks as f32 / generation.total_chunks.max(1) as f32 * 100.0,
            generation.populated_chunks,
            generation.total_chunks
        ),
        GenerationPhase::Ready => format!(
            "World ready\n{} chunks, {} waterways",
            generation.generated_chunks, generation.carved_rivers
        ),
    };
    if progress_text.0 != status {
        progress_text.0 = status;
    }
    let player_chunk = players
        .single()
        .ok()
        .map(|player| world_to_chunk(player.translation.xy()));
    let rendering_changed = debug_map.rendered_chunks.len() != render_world.chunks.len()
        || render_world
            .chunks
            .keys()
            .any(|chunk| !debug_map.rendered_chunks.contains(chunk));
    let refresh_existing = rendering_changed || world.is_changed();
    // Do not mark the Image asset modified (and upload it to the GPU) when the
    // generated chunks, visible chunks and player marker are all unchanged.
    if generation.generated_chunks == debug_map.generated_chunks
        && !refresh_existing
        && player_chunk == debug_map.player_chunk
    {
        return;
    }
    let Some(mut image) = images.get_mut(&debug_map.image_handle) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };

    let mode = debug_map.mode;
    // Paint newly generated chunks in the selected world's stable scan order.
    for index in debug_map.generated_chunks..generation.generated_chunks {
        let chunk = mode.chunk_position(index);
        paint_world_debug_pixel(
            data,
            chunk,
            world_debug_chunk_color(&world, &render_world, chunk),
            mode,
        );
    }
    // Repaint both old and new render sets, including chunks that streamed out.
    if refresh_existing {
        for &chunk in debug_map
            .rendered_chunks
            .iter()
            .chain(render_world.chunks.keys())
        {
            paint_world_debug_pixel(
                data,
                chunk,
                world_debug_chunk_color(&world, &render_world, chunk),
                mode,
            );
        }
    }
    if let Some(chunk) = debug_map.player_chunk {
        paint_world_debug_pixel(
            data,
            chunk,
            world_debug_chunk_color(&world, &render_world, chunk),
            mode,
        );
    }
    if let Some(chunk) = player_chunk {
        paint_world_debug_pixel(data, chunk, [255, 76, 76, 255], mode);
    }
    debug_map.generated_chunks = generation.generated_chunks;
    debug_map.rendered_chunks = render_world.chunks.keys().copied().collect();
    debug_map.player_chunk = player_chunk;
}

fn update_debug_info(
    display_mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    mut debug_text: Single<&mut Text, With<DebugInfoText>>,
    world: Res<PhysicalWorld>,
    players: Query<(&Transform, &FacingDirection), With<crate::player::Player>>,
    clock: Option<Res<crate::daycycle::DayCycle>>,
    creatures: Query<(Entity, &Name, &crate::creatures::ai::CreatureAiState, &crate::physics::PhysicalTranslation, &crate::creatures::behavior::Navigation, &crate::creatures::definition::BehaviorSettings, Option<&crate::creatures::animation::AnimalAnimationPlayer>)>,
) {
    if matches!(*display_mode, DisplayMode::Normal) {
        return;
    }

    // Using get_single prevents rapid overwriting if multiple cameras exist,
    // and safely does nothing if the player hasn't spawned yet.
    if let Ok((transform, facing)) = players.single() {
        let bevy_pos = transform.translation;
        let exact_world_pos = world_to_tile(bevy_pos.xy());
        let tile_pos = world_to_int_tile(bevy_pos.xy());

        let heading = if matches!(*display_mode, DisplayMode::Developer) {
            let selected = match *view {
                DeveloperView::WorldGeneration => "World generation",
                DeveloperView::ZLayers => "Z layers\nRed: Y-sort pivot | Green: entity position",
                DeveloperView::Heights => {
                    "Terrain heights\nOutline color = elevation modulo 6\n\
                    0 cyan | 1 orange | 2 violet\n3 lime | 4 pink | 5 yellow"
                }
                DeveloperView::CreatureAi => "Creature AI\nCyan: route | Yellow: goal | Red: threat\nF6: clock pause/resume | F7: +1h | F8: 08:00",
            };
            format!("F3 DEBUG | 1: World gen | 2: Z layers | 3: Heights | 4: AI\nView: {selected}")
        } else {
            "DEBUG".to_string()
        };
        let mut info = format!(
            "{heading}\nTile Position: X: {:.2}, Y: {:.2}\n\
            Bevy Position: X: {:.2}, Y: {:.2}, Z: {:.2}\n\
            Biome: {:?}\n\
            Facing: {:?}\n\
            Elevation: {:?}\n\
            Foliage: {:?}\n\
            ",
            exact_world_pos.x,
            exact_world_pos.y,
            bevy_pos.x,
            bevy_pos.y,
            bevy_pos.z,
            world.get_biome(tile_pos),
            facing,
            world.get_elevation(tile_pos),
            world.get_foliage(tile_pos)
        );
        if matches!(*display_mode, DisplayMode::Developer) && *view == DeveloperView::CreatureAi {
            if let Some(clock) = clock.as_deref() {
                let minutes = (clock.current_time * 1440.0) as u32;
                info.push_str(&format!("\nDay {} {:02}:{:02} ({})\n", clock.day + 1, minutes / 60, minutes % 60, if clock.enabled { "running" } else { "paused" }));
            }
            let mut rows: Vec<_> = creatures.iter().collect();
            rows.sort_by_key(|(entity, ..)| entity.to_bits());
            for (entity, name, state, position, nav, settings, animation) in rows {
                info.push_str(&format!("\n{name} {entity:?}: {:?}\nTask: {:?} | Tile: {:?}\n{}\nTarget: {:?} | Goal: {:?}\nRoute: {} nodes | A*: {} expanded\nSpeed: {:.0}px/s | Harvest: {:.1}s\n", state.activity, state.scheduled_task, world_to_int_tile(position.0), nav.status, nav.target, nav.goal, nav.remaining().len(), nav.expanded, nav.speed, nav.harvest_seconds));
                info.push_str(&format!("Water avoidance: {:.1}\n", settings.water_avoidance));
                if let Some(animation) = animation {
                    info.push_str(&format!("Animation: {:?} | {:?} | Frame {}\n", animation.current, animation.facing, animation.frame));
                }
            }
        }
        if debug_text.0 != info {
            debug_text.0 = info;
        }
    }
}

fn creature_ai_clock_controls(
    mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    keys: Res<ButtonInput<KeyCode>>,
    clock: Option<ResMut<crate::daycycle::DayCycle>>,
) {
    if !matches!(*mode, DisplayMode::Developer) || *view != DeveloperView::CreatureAi { return; }
    let Some(mut clock) = clock else { return; };
    if keys.just_pressed(KeyCode::F6) { clock.enabled = !clock.enabled; }
    if keys.just_pressed(KeyCode::F7) {
        clock.current_time += 1.0 / 24.0;
        if clock.current_time >= 1.0 {
            clock.current_time -= 1.0;
            clock.day = clock.day.saturating_add(1);
        }
    }
    if keys.just_pressed(KeyCode::F8) { clock.current_time = 8.0 / 24.0; }
}

fn debug_creature_paths(
    mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    projection: Res<TileRenderingMode>,
    creatures: Query<(&crate::physics::PhysicalTranslation, &crate::creatures::behavior::Navigation, &crate::creatures::ai::CreatureAiState)>,
    positions: Query<&crate::physics::PhysicalTranslation>,
    mut gizmos: Gizmos,
) {
    use crate::creatures::ai::Activity;
    if !matches!(*mode, DisplayMode::Developer) || *view != DeveloperView::CreatureAi { return; }
    let projected = |p: Vec2| p * Vec2::new(1.0, projection.vertical_scale());
    for (position, nav, state) in &creatures {
        let origin = projected(position.0);
        let mut previous = origin;
        for &tile in nav.remaining() {
            let next = projected(crate::world_control::tile_to_world(tile));
            gizmos.line_2d(previous, next, Color::srgb(0.0, 1.0, 1.0));
            gizmos.circle_2d(next, 1.0, Color::srgb(0.0, 1.0, 1.0));
            previous = next;
        }
        if let Some(goal) = nav.goal {
            gizmos.circle_2d(projected(crate::world_control::tile_to_world(goal)), 4.0, Color::srgb(1.0, 0.9, 0.0));
        }
        let target = match state.activity {
            Activity::Escaping { predator } | Activity::Wary { predator } => Some(predator),
            _ => nav.target,
        };
        if let Some(target) = target.and_then(|e| positions.get(e).ok()) {
            gizmos.line_2d(origin, projected(target.0), Color::srgb(1.0, 0.25, 0.2));
        }
    }
}

fn debug_camera_view(
    mut gizmos: Gizmos,
    display_mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    players: Query<&Transform, With<crate::player::player_camera::PlayerCamera>>,
) {
    if !matches!(*display_mode, DisplayMode::Developer) || *view != DeveloperView::WorldGeneration {
        return;
    }

    for player_transform in &players {
        gizmos.rect_2d(
            Isometry2d::from_translation(player_transform.translation.xy()),
            Vec2::new(28. * TILE_SIZE, 15.5 * TILE_SIZE),
            Color::srgb(0.0, 1.0, 0.0), // Green for Camera View
        );
    }
}

fn debug_generated_chunks(
    mut gizmos: Gizmos,
    display_mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    render_world: Res<RenderWorld>,
) {
    if !matches!(*display_mode, DisplayMode::Developer) || *view != DeveloperView::WorldGeneration {
        return;
    }

    // Abstracting out the math to make it cleaner and more performant
    let chunk_pixel_size = CHUNK_SIZE as f32 * TILE_SIZE;
    let offset = (chunk_pixel_size / 2.0) + (0.5 * TILE_SIZE);

    // The full map lives in the UI diagnostic; only outline active render
    // chunks in-world so developer mode stays responsive on large maps.
    for chunk_pos in render_world.chunks.keys() {
        let center_x = (chunk_pos.x as f32 * chunk_pixel_size) + offset;
        let center_y = (chunk_pos.y as f32 * chunk_pixel_size) + offset;

        gizmos.rect_2d(
            Isometry2d::from_translation(Vec2::new(center_x, center_y)),
            Vec2::splat(chunk_pixel_size),
            Color::srgb(0.15, 0.95, 0.4),
        );
    }
}

/// Highlights the exact world tile currently occupied by the player.
fn debug_player_tile(
    mut gizmos: Gizmos,
    display_mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    players: Query<&Transform, With<crate::player::Player>>,
) {
    if matches!(*display_mode, DisplayMode::Normal)
        || (matches!(*display_mode, DisplayMode::Developer)
            && *view != DeveloperView::WorldGeneration)
    {
        return;
    }

    for player_transform in &players {
        let player_position = player_transform.translation.xy();
        let tile = world_to_int_tile(player_position);
        let center = tile.as_vec2() * TILE_SIZE + Vec2::splat(TILE_SIZE / 2.0);
        gizmos.rect_2d(
            Isometry2d::from_translation(center),
            Vec2::splat(TILE_SIZE - 1.0),
            Color::srgb(0.15, 0.95, 1.0),
        );
        // Marks the actual transform position, which can differ from the tile center.
        gizmos.circle_2d(player_position, 2.0, Color::srgb(1.0, 0.15, 0.2));
    }
}

/// Draw entity positions in green and Y-sort pivots in red. Gizmos are frame
/// local, so both markers disappear immediately when leaving the Z-layer view.
fn debug_y_sort_pivots(
    mut gizmos: Gizmos<ZLayerGizmos>,
    display_mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    entities: Query<
        (
            &Transform,
            Option<&YSortOffset>,
            Option<&ViewVisibility>,
            Option<&InheritedVisibility>,
        ),
        With<YSort>,
    >,
) {
    if !matches!(*display_mode, DisplayMode::Developer) || *view != DeveloperView::ZLayers {
        return;
    }
    for (transform, offset, visible, inherited) in &entities {
        if visible.is_some_and(|value| !value.get()) || inherited.is_some_and(|value| !value.get())
        {
            continue;
        }
        let position = transform.translation.xy();
        let pivot = y_sort_pivot(position, offset.map_or(0.0, |value| value.0));
        // A larger green dot stays visible around the red pivot at zero offset.
        gizmos
            .circle_2d(position, 0.5, Color::srgb(0.08, 1.0, 0.08))
            .resolution(8);
        gizmos
            .circle_2d(pivot, 0.25, Color::srgb(1.0, 0.08, 0.08))
            .resolution(8);
    }
}

/// Only outline tiles intersecting the upright orthographic gameplay camera.
/// Insetting each outline leaves both colors visible along a height boundary.
fn debug_terrain_heights(
    mut gizmos: Gizmos<TerrainHeightGizmos>,
    display_mode: Res<DisplayMode>,
    view: Res<DeveloperView>,
    generation: Res<WorldGenerationProgress>,
    world: Res<PhysicalWorld>,
    rendering_mode: Res<TileRenderingMode>,
    cameras: Query<(&Transform, &Projection), With<crate::player::player_camera::PlayerCamera>>,
) {
    if !matches!(*display_mode, DisplayMode::Developer)
        || *view != DeveloperView::Heights
        || !generation.is_ready()
    {
        return;
    }
    let scale = Vec2::new(1.0, rendering_mode.vertical_scale());
    for (transform, projection) in &cameras {
        let Projection::Orthographic(projection) = projection else {
            continue;
        };
        let minimum = world_to_int_tile((transform.translation.xy() + projection.area.min) / scale)
            .max(IVec2::splat(WORLD_MIN_CHUNK * CHUNK_SIZE as i32));
        let maximum = world_to_int_tile((transform.translation.xy() + projection.area.max) / scale)
            .min(IVec2::splat((WORLD_MAX_CHUNK + 1) * CHUNK_SIZE as i32 - 1));
        for y in minimum.y..=maximum.y {
            for x in minimum.x..=maximum.x {
                let tile = IVec2::new(x, y);
                let Some(elevation) = world.get_elevation(tile) else {
                    continue;
                };
                let color = HEIGHT_OUTLINE_COLORS
                    [elevation.rem_euclid(HEIGHT_OUTLINE_COLORS.len() as i32) as usize];
                gizmos.rect_2d(
                    Isometry2d::from_translation(
                        (tile.as_vec2() * TILE_SIZE + Vec2::splat(TILE_SIZE / 2.0)) * scale,
                    ),
                    Vec2::splat(TILE_SIZE - 1.0) * scale,
                    color,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_world_debug_map_uses_the_selected_world_bounds() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .insert_resource(WorldGenerationMode::Debug)
            .add_systems(Startup, setup_world_debug_map);
        app.update();
        let map = app.world().resource::<WorldDebugMapData>();
        let image = app
            .world()
            .resource::<Assets<Image>>()
            .get(&map.image_handle)
            .unwrap();
        assert_eq!(image.texture_descriptor.size.width, 16);
        assert_eq!(image.texture_descriptor.size.height, 16);
        let mut data = vec![0; 16 * 16 * 4];
        paint_world_debug_pixel(&mut data, IVec2::new(-8, 7), [1, 2, 3, 255], map.mode);
        paint_world_debug_pixel(&mut data, IVec2::new(7, -8), [4, 5, 6, 255], map.mode);
        assert_eq!(&data[..4], &[1, 2, 3, 255]);
        assert_eq!(&data[data.len() - 4..], &[4, 5, 6, 255]);
        let before = data.clone();
        paint_world_debug_pixel(&mut data, IVec2::new(8, 0), [255; 4], map.mode);
        assert_eq!(data, before);
    }
    use crate::world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk, TileType};

    #[test]
    fn numbered_views_keep_fps_and_diagnostics_and_swap_only_the_overlay() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<FpsOverlayConfig>()
            .init_resource::<DeveloperView>()
            .init_resource::<PhysicalWorld>()
            .insert_resource(WorldGenerationProgress {
                phase: GenerationPhase::Ready,
                ..default()
            })
            .insert_resource(DisplayMode::Normal)
            .add_systems(Startup, (debug_init, setup_world_debug_map))
            .add_systems(PostStartup, style_fps_panel)
            .add_systems(Update, (switch_display_modes, update_debug_info).chain());
        let fps_root = app
            .world_mut()
            .spawn((Node::default(), GlobalZIndex(FPS_OVERLAY_ZINDEX)))
            .id();
        app.world_mut().spawn((
            crate::player::Player,
            Transform::default(),
            FacingDirection::South,
        ));
        let press = |app: &mut App, key| {
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.reset_all();
            input.press(key);
            app.update();
        };
        let map_visible = |app: &mut App| {
            let world = app.world_mut();
            let mut query = world.query_filtered::<&Visibility, With<WorldDebugMapUi>>();
            *query.single(world).unwrap() != Visibility::Hidden
        };
        for key in [KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4] {
            press(&mut app, key);
        }
        assert_eq!(
            *app.world().resource::<DeveloperView>(),
            DeveloperView::WorldGeneration,
            "number keys outside F3 must not change debug views"
        );
        press(&mut app, KeyCode::F3);
        assert!(map_visible(&mut app));
        for key in [KeyCode::Digit2, KeyCode::Numpad2] {
            press(&mut app, key);
            assert_eq!(
                *app.world().resource::<DeveloperView>(),
                DeveloperView::ZLayers
            );
            assert!(!map_visible(&mut app));
            let fps = app.world().resource::<FpsOverlayConfig>();
            assert!(fps.enabled && fps.frame_time_graph_config.enabled);
            assert_eq!(
                *app.world().get::<Visibility>(fps_root).unwrap(),
                Visibility::Inherited
            );
            let world = app.world_mut();
            let mut query = world.query_filtered::<(&Visibility, &Text, &TextFont, &BackgroundColor), With<DebugInfoText>>();
            let (visible, text, font, background) = query.single(world).unwrap();
            assert_eq!(*visible, Visibility::Inherited);
            assert!(
                text.0.contains("Z layers")
                    && text.0.contains("Biome:")
                    && text.0.contains("Elevation:")
            );
            assert!(matches!(font.font_size, FontSize::Px(value) if value == 14.0));
            let alpha = background.0.to_srgba().alpha;
            assert!(alpha > 0.0 && alpha < 1.0);
            press(&mut app, KeyCode::Numpad1);
            assert!(map_visible(&mut app));
        }
        for key in [KeyCode::Digit3, KeyCode::Numpad3] {
            press(&mut app, key);
            assert_eq!(
                *app.world().resource::<DeveloperView>(),
                DeveloperView::Heights
            );
            assert!(!map_visible(&mut app));
            assert!(app.world().resource::<FpsOverlayConfig>().enabled);
            let world = app.world_mut();
            let mut query = world.query_filtered::<&Text, With<DebugInfoText>>();
            let text = query.single(world).unwrap();
            assert!(text.0.contains("Terrain heights") && text.0.contains("elevation modulo 6"));
            press(&mut app, KeyCode::Digit1);
            assert!(map_visible(&mut app));
        }
        for key in [KeyCode::Digit4, KeyCode::Numpad4] {
            press(&mut app, key);
            assert_eq!(*app.world().resource::<DeveloperView>(), DeveloperView::CreatureAi);
            assert!(!map_visible(&mut app));
            let world = app.world_mut();
            let mut query = world.query_filtered::<&Text, With<DebugInfoText>>();
            assert!(query.single(world).unwrap().0.contains("Creature AI"));
        }
        let alpha = app
            .world()
            .get::<BackgroundColor>(fps_root)
            .unwrap()
            .0
            .to_srgba()
            .alpha;
        assert!(alpha > 0.0 && alpha < 1.0);
        press(&mut app, KeyCode::F1);
        assert!(!map_visible(&mut app));
        assert_eq!(
            *app.world().get::<Visibility>(fps_root).unwrap(),
            Visibility::Hidden
        );
    }

    #[test]
    fn chunk_color_uses_the_most_common_biome_and_breaks_ties_stably() {
        let mut chunk = Chunk {
            elevation: [[1; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
        };
        for (index, biome) in chunk.biome.iter_mut().flatten().enumerate() {
            *biome = if index < 26 {
                BiomeType::Forest
            } else if index < 50 {
                BiomeType::Plains
            } else {
                BiomeType::Ocean
            };
        }
        assert_eq!(
            majority_chunk_biome(&chunk),
            BiomeType::Forest,
            "use the most common biome even without a strict >50% majority"
        );
        let mut world = PhysicalWorld::default();
        world.insert_chunk(IVec2::ZERO, chunk);
        assert_eq!(
            world_debug_chunk_color(&world, &RenderWorld::default(), IVec2::ZERO),
            world_biome_color(BiomeType::Forest)
        );
        assert_eq!(
            world_debug_chunk_color(&world, &RenderWorld::default(), IVec2::X),
            [0, 0, 0, 255]
        );
        for (index, biome) in chunk.biome.iter_mut().flatten().enumerate() {
            *biome = if index < 32 {
                BiomeType::Forest
            } else {
                BiomeType::Ocean
            };
        }
        assert_eq!(majority_chunk_biome(&chunk), BiomeType::Ocean);
    }

    #[test]
    fn loading_map_updates_incrementally_and_f3_keeps_working() {
        #[derive(Resource, Default)]
        struct ImageChanges(Vec<bool>);
        let mut app = App::new();
        app.init_resource::<ImageChanges>()
            .add_systems(
                PostUpdate,
                |images: Res<Assets<Image>>, mut changes: ResMut<ImageChanges>| {
                    changes.0.push(images.is_changed())
                },
            )
            .init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<FpsOverlayConfig>()
            .init_resource::<DeveloperView>()
            .init_resource::<WorldGenerationProgress>()
            .init_resource::<PhysicalWorld>()
            .init_resource::<RenderWorld>()
            .insert_resource(DisplayMode::Normal)
            .add_systems(Startup, (debug_init, setup_world_debug_map))
            .add_systems(
                Update,
                (switch_display_modes, update_world_debug_map).chain(),
            );
        let visibility = |app: &mut App| {
            let world = app.world_mut();
            let mut query = world.query_filtered::<&Visibility, With<WorldDebugMapUi>>();
            *query.single(world).unwrap()
        };
        let pixel = |app: &App, chunk: IVec2| {
            let handle = &app.world().resource::<WorldDebugMapData>().image_handle;
            let images = app.world().resource::<Assets<Image>>();
            let image = images.get(handle).unwrap();
            let data = image.data.as_ref().unwrap();
            let x = (chunk.x - WORLD_MIN_CHUNK) as u32;
            let y = (WORLD_MAX_CHUNK - chunk.y) as u32;
            let offset = ((y * WORLD_DEBUG_MAP_SIZE + x) * 4) as usize;
            data[offset..offset + 4].to_vec()
        };
        app.update();
        assert_eq!(
            visibility(&mut app),
            Visibility::Inherited,
            "progress must appear without pressing F3"
        );
        assert_eq!(
            pixel(&app, WorldGenerationProgress::chunk_position(0)),
            [0, 0, 0, 255]
        );
        for index in 0..2 {
            let position = WorldGenerationProgress::chunk_position(index);
            app.world_mut()
                .resource_mut::<PhysicalWorld>()
                .insert_chunk(
                    position,
                    Chunk {
                        elevation: [[-1; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                        biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    },
                );
            let mut progress = app.world_mut().resource_mut::<WorldGenerationProgress>();
            progress.phase = GenerationPhase::Terrain;
            progress.generated_chunks = index + 1;
            app.update();
            for generated in 0..=index {
                assert_eq!(
                    pixel(&app, WorldGenerationProgress::chunk_position(generated)),
                    world_biome_color(BiomeType::Ocean)
                );
            }
            assert_eq!(
                pixel(&app, WorldGenerationProgress::chunk_position(index + 1)),
                [0, 0, 0, 255]
            );
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F3);
        app.update();
        assert!(matches!(
            *app.world().resource::<DisplayMode>(),
            DisplayMode::Developer
        ));
        assert!(app.world().resource::<FpsOverlayConfig>().enabled);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<WorldGenerationProgress>()
            .phase = GenerationPhase::Rivers;
        app.update();
        let text = |app: &mut App| {
            let world = app.world_mut();
            let mut query = world.query_filtered::<&Text, With<WorldDebugMapProgressText>>();
            query.single(world).unwrap().0.clone()
        };
        assert!(text(&mut app).contains("Carving waterways"));
        app.world_mut()
            .resource_mut::<WorldGenerationProgress>()
            .phase = GenerationPhase::Props;
        app.update();
        assert!(text(&mut app).contains("Placing world props"));
        app.world_mut()
            .resource_mut::<WorldGenerationProgress>()
            .phase = GenerationPhase::Ready;
        app.update();
        assert_eq!(
            visibility(&mut app),
            Visibility::Inherited,
            "F3 should keep the map open after loading"
        );
        assert!(text(&mut app).contains("World ready"));
        app.update();
        assert_eq!(
            app.world().resource::<ImageChanges>().0.last(),
            Some(&false),
            "an idle biome map must not dirty the image asset every frame"
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F1);
        app.update();
        assert_eq!(visibility(&mut app), Visibility::Hidden);
        // Loading takes priority over normal mode until the world is ready.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<WorldGenerationProgress>()
            .phase = GenerationPhase::Terrain;
        app.update();
        assert_eq!(visibility(&mut app), Visibility::Inherited);
    }
}
