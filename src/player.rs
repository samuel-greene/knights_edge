use bevy::{audio, prelude::*, transform::TransformSystems};
use bevy_spritesheet_animation::{plugin::AnimationSystemSet, prelude::*};

pub mod player_camera;
pub mod player_ui;
pub mod player_movement_physics;

use player_camera::*;

use crate::{
    graphics::{
        animations::{AnimationState, DirectionalAnimationSet, FacingDirection},
        fade_effect::Sight,
        reflection::{PlayerWaterReflections, create_reflection_quad, update_player_water_reflection},
        shadow::Shadow,
    },
    inventory::Inventory,
    physics,
    sound::{LoopingSound, PlaySound, SoundAssets, SoundLocation},
    world_control::{TILE_SIZE, TileType, world_to_int_tile},
    world_generation::{FoliageType, PhysicalWorld, world_is_ready},
    world_rendering::{YSort, YSortOffset, water_surface_z_at},
};

const PLAYER_SPRITE_SIZE: Vec2 = Vec2::new(TILE_SIZE, TILE_SIZE * 2.0);
const PLAYER_SPRITE_CENTER_Y: f32 = PLAYER_SPRITE_SIZE.y * 0.4;
const WADING_OFFSET: f32 = 4.0;
const WADING_EXPOSED_FRACTION: f32 = 3.0 / 4.0;
const WADING_TRANSITION_DISTANCE: f32 = TILE_SIZE * 0.5;
const FOOTSTEP_SOUND: &str = "player_footstep";
const WALK_STEP_INTERVAL: f32 = 0.32;
const SPRINT_STEP_INTERVAL: f32 = 0.18;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app
            .init_resource::<player_ui::ItemDial>()
            .add_systems(Startup, (
                spawn_player,
                player_ui::setup_ui
            ))
            .add_systems(
                // The `RunFixedMainLoop` schedule allows us to schedule systems to run before and after the fixed timestep loop.
                RunFixedMainLoop,
                (
                    (
                        // Accumulate our input before the fixed timestep loop to tell the physics simulation what it should do during the fixed timestep.
                        player_movement_physics::accumulate_player_input.run_if(crate::world_generation::world_is_ready),
                        // boost_forward.run_if(input_just_pressed(KeyCode::KeyL)),
                    )
                        .chain()
                        .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
                    (
                        // Clear our accumulated input after it was processed during the fixed timestep.
                        // By clearing the input *after* the fixed timestep, we can still use `AccumulatedInput` inside `FixedUpdate` if we need it.
                        player_movement_physics::clear_input.run_if(physics::did_fixed_timestep_run_this_frame),
                    )
                )
            )
            .add_systems(PreUpdate,
                player_ui::handle_item_dial_input
                    .after(bevy::input::InputSystems)
                    .run_if(crate::world_editor::gameplay_actions_enabled),
            )
            .add_systems(Update, (
                player_camera::update_camera,
                player_camera::zoom_camera.run_if(crate::world_editor::gameplay_keyboard_available),
                update_running_loop,
                emit_footsteps.run_if(world_is_ready),
                sync_player_dust_motion,
                player_ui::update_player_health_bar,
            ))
            .add_systems(
                PostUpdate,
                (
                    update_player_terrain,
                    update_player_water_sprite,
                    update_player_water_reflection,
                )
                    .chain()
                    .run_if(world_is_ready)
                    .after(AnimationSystemSet)
                    .before(TransformSystems::Propagate),
            )
            .add_systems(PostUpdate,
                player_ui::update_held_item_ui
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Prepare),
            );
    }
}

// Components
#[derive(Component)]
pub struct Player;

#[derive(Component)]
pub(crate) struct PlayerVisuals {
    pub sprite: Entity,
    submerged: Entity,
}

#[derive(Component)]
pub struct PlayerSpeed(pub f32);

#[derive(Component, Debug, Clone, Copy)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

impl Health {
    pub fn new(current: f32, max: f32) -> Self {
        Self { current, max }
    }

    pub fn heal(&mut self, amount: f32) {
        self.current = (self.current + amount).min(self.max);
    }

    pub fn take_damage(&mut self, amount: f32) {
        self.current = (self.current - amount).max(0.0);
    }

    pub fn fraction(&self) -> f32 {
        if self.max <= 0.0 { 0.0 } else { (self.current / self.max).clamp(0.0, 1.0) }
    }
}

#[derive(Component, Debug, Clone)]
pub struct AttackCooldown(pub Timer);


// Systems
pub fn spawn_player(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut sounds: ResMut<SoundAssets>,
    mut animations: ResMut<Assets<Animation>>,
    mut atlas_layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let image = asset_server.load("animations/player/new_8_dir_player.png");
    let spritesheet = Spritesheet::new(&image, 8, 12);

    // The final character occupies rows 6–8. Row 7 is idle; rows 6 and 8
    // are the two movement frames. Columns run N, NE, E, SE, S, SW, W, NW.
    let (idle_up, idle_up_right, idle_right, idle_down_right, idle_down, idle_down_left, idle_left, idle_up_left) = {
        let mut idle = |column| animations.add(spritesheet.create_animation().add_cell(column, 10).build());
        (idle(0), idle(1), idle(2), idle(3), idle(4), idle(5), idle(6), idle(7))
    };
    let (walk_up, walk_up_right, walk_right, walk_down_right, walk_down, walk_down_left, walk_left, walk_up_left) = {
        let mut moving = |column| animations.add(
            spritesheet.create_animation().add_cells([(column, 9), (column, 11)]).build(),
        );
        (moving(0), moving(1), moving(2), moving(3), moving(4), moving(5), moving(6), moving(7))
    };

    let animation_set = DirectionalAnimationSet {
        idle_down: idle_down.clone(),
        idle_up,
        idle_right,
        idle_left,
        idle_down_right,
        idle_down_left,
        idle_up_right,
        idle_up_left,
        walk_down: walk_down.clone(),
        walk_up: walk_up.clone(),
        walk_right: walk_right.clone(),
        walk_left: walk_left.clone(),
        walk_down_right: walk_down_right.clone(),
        walk_down_left: walk_down_left.clone(),
        walk_up_right: walk_up_right.clone(),
        walk_up_left: walk_up_left.clone(),
        // This sheet uses the same two frames for walking and sprinting.
        run_down: walk_down,
        run_up: walk_up,
        run_right: walk_right,
        run_left: walk_left,
        run_down_right: walk_down_right,
        run_down_left: walk_down_left,
        run_up_right: walk_up_right,
        run_up_left: walk_up_left,
    };

    let mut sprite = spritesheet.with_size_hint(128, 288).sprite(&mut atlas_layouts);
    // Render the 16×32 frame at the world tile pixel scale.
    sprite.custom_size = Some(PLAYER_SPRITE_SIZE);
    let submerged_sprite = sprite.clone();

    for (name, volume) in [("forest_ambient", 0.15), ("field_theme", 0.2)] {
        let mut background = commands.spawn(LoopingSound {
            name,
            location: SoundLocation::Global,
        });
        if let Some(source) = sounds.load(&asset_server, name) {
            background.insert((
                AudioPlayer::new(source),
                PlaybackSettings::LOOP.with_volume(audio::Volume::Linear(volume)),
            ));
        }
    }

    // --- Player entity ---
    let mut e = commands.spawn((
        Player,
        SpatialListener::new(0.5),
        YSort,
        YSortOffset(-0.5),
        Transform::from_xyz(0.0, 0.0, 5.0),
        Visibility::default(),
        
        physics::PhysicsObject,
        player_movement_physics::PlayerController,
        
        animation_set,
        AnimationState::Locomotion,
    ));
    if sounds.load(&asset_server, FOOTSTEP_SOUND).is_none()
        && let Some(source) = sounds.load(&asset_server, "grass_running")
    {
        e.insert((AudioPlayer::new(source), PlaybackSettings::LOOP.paused()));
    }

    e.insert((
        crate::graphics::particle_effects::MovementDustEmitter::default(),
        FacingDirection::South,
        Shadow(Vec2::new(-0.5, 4.2)),
        StandingOn(TileType::Grass),
        TilePosition(ivec2(0, 0)),
        PlayerSpeed(6.0),
        IsSprinting(false),
        IsMoving(false),
        Health::new(75.0, 100.0),
        AttackCooldown(Timer::from_seconds(0.35, TimerMode::Once)),
        Sight { distance: 4.5 },
        Inventory::default().with_capacity(10),
        // Equipment::default()
    ));

    let player_entity = e.id();
    drop(e);
    let sprite = commands
        .spawn((
            sprite,
            SpritesheetAnimation::new(idle_down),
            Transform::from_xyz(0.0, PLAYER_SPRITE_CENTER_Y, 0.0),
            ChildOf(player_entity),
        ))
        .id();
    let submerged = commands
        .spawn((submerged_sprite, Visibility::Hidden, ChildOf(player_entity)))
        .id();
    commands.entity(player_entity).insert((
        PlayerVisuals { sprite, submerged },
        PlayerWaterReflections {
            mesh: meshes.add(create_reflection_quad(Vec2::ONE)),
            tiles: Vec::new(),
            entities: Vec::new(),
        },
    ));

    spawn_player_camera(commands);
}

fn update_running_loop(players: Query<(&IsMoving, &AudioSink), With<Player>>) {
    for (is_moving, sink) in &players {
        if is_moving.0 {
            sink.play();
        } else {
            sink.pause();
        }
    }
}

#[derive(Default)]
struct FootstepCadence {
    previous_position: Option<Vec2>,
    until_next: f32,
}

fn emit_footsteps(
    player: Single<(&Transform, &IsMoving, &IsSprinting), With<Player>>,
    time: Res<Time>,
    world: Res<PhysicalWorld>,
    mut cadence: Local<FootstepCadence>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let (transform, moving, sprinting) = player.into_inner();
    let position = transform.translation.xy();
    let previous_position = cadence.previous_position.replace(position);
    if !moving.0 {
        cadence.until_next = 0.0;
        return;
    }
    cadence.until_next -= time.delta_secs();
    if cadence.until_next > 0.0 || previous_position.is_none_or(|previous| previous == position) {
        return;
    }

    cadence.until_next = if sprinting.0 {
        SPRINT_STEP_INTERVAL
    } else {
        WALK_STEP_INTERVAL
    };
    sounds.write(PlaySound::new(
        FOOTSTEP_SOUND,
        SoundLocation::World(position),
        0.7,
    ));
    if matches!(
        world.get_foliage(world_to_int_tile(position)),
        Some(FoliageType::TallGrass | FoliageType::DenseGrass | FoliageType::DeadGrass)
    ) {
        sounds.write(PlaySound::spatial("grass_rustle", position, 0.32));
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandingOn(pub TileType);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePosition(pub IVec2);

fn update_player_terrain(
    mut players: Query<
        (&Transform, &mut TilePosition, &mut StandingOn, &mut PlayerSpeed),
        With<Player>,
    >,
    physical_world: Res<PhysicalWorld>,
) {
    for (transform, mut tile, mut standing_on, mut speed) in &mut players {
        let position = world_to_int_tile(transform.translation.xy());
        let surface = physical_world.get_tile(position).unwrap_or(TileType::Grass);
        tile.set_if_neq(TilePosition(position));
        standing_on.set_if_neq(StandingOn(surface));
        let movement_speed = if surface == TileType::Water { 2.0 } else { 4.0 };
        if speed.0 != movement_speed {
            speed.0 = movement_speed;
        }
    }
}

/// A deterministic state component for sprinting. 
/// If an entity has this and it is set to `true`, they will play running animations while moving.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct IsSprinting(pub bool);

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct IsMoving(pub bool);

pub(crate) fn sync_player_dust_motion(
    mut players: Query<(&IsMoving, &IsSprinting, &crate::physics::Velocity, &mut crate::graphics::particle_effects::MovementDustMotion), With<Player>>,
) {
    for (moving, sprinting, velocity, mut dust) in &mut players {
        dust.velocity = if moving.0 { velocity.0 } else { Vec2::ZERO };
        dust.running = sprinting.0;
    }
}

fn wading_progress(world: &PhysicalWorld, tile: IVec2, position: Vec2) -> f32 {
    let mut distance = WADING_TRANSITION_DISTANCE;
    for y in -1..=1 {
        for x in -1..=1 {
            let neighbor = tile + IVec2::new(x, y);
            if world.get_tile(neighbor) == Some(TileType::Water) {
                continue;
            }
            let min = neighbor.as_vec2() * TILE_SIZE;
            let nearest = position.clamp(min, min + Vec2::splat(TILE_SIZE));
            distance = distance.min(position.distance(nearest));
        }
    }
    distance / WADING_TRANSITION_DISTANCE
}

fn update_player_water_sprite(
    players: Query<(&PlayerVisuals, &Transform, &TilePosition, &StandingOn), With<Player>>,
    mut sprites: Query<(&mut Sprite, &mut Transform, &mut Visibility), Without<Player>>,
    atlas_layouts: Res<Assets<TextureAtlasLayout>>,
    physical_world: Res<PhysicalWorld>,
) {
    for (visuals, player, tile, standing_on) in &players {
        let Ok([upper, lower]) = sprites.get_many_mut([visuals.sprite, visuals.submerged]) else {
            continue;
        };
        let (mut upper, mut upper_transform, _) = upper;
        let (mut lower, mut lower_transform, mut lower_visibility) = lower;

        let frame = upper
            .texture_atlas
            .as_ref()
            .and_then(|atlas| atlas.texture_rect(&atlas_layouts));
        let immersion = if standing_on.0 == TileType::Water {
            wading_progress(&physical_world, tile.0, player.translation.xy())
        } else {
            0.0
        };
        let Some(frame) = frame.filter(|_| immersion > 0.0) else {
            if upper.rect.is_some() {
                upper.rect = None;
                upper.custom_size = Some(PLAYER_SPRITE_SIZE);
            }
            upper_transform.set_if_neq(Transform::from_xyz(0.0, PLAYER_SPRITE_CENTER_Y, 0.0));
            lower_visibility.set_if_neq(Visibility::Hidden);
            continue;
        };

        // Sprite rectangles are relative to the atlas cell, so both crops advance
        // with the animation. Their centered quads meet at the same world-space line.
        let frame_size = frame.size().as_vec2();
        let exposed_fraction = 1.0 - immersion * (1.0 - WADING_EXPOSED_FRACTION);
        let exposed_pixels = frame_size.y * exposed_fraction;
        let source_split = if upper.flip_y {
            frame_size.y - exposed_pixels
        } else {
            exposed_pixels
        };
        let upper_height = PLAYER_SPRITE_SIZE.y * (exposed_pixels / frame_size.y);
        let lower_height = PLAYER_SPRITE_SIZE.y - upper_height;
        let top = Rect::new(0.0, 0.0, frame_size.x, source_split);
        let bottom = Rect::new(0.0, source_split, frame_size.x, frame_size.y);
        let (upper_rect, lower_rect) = if upper.flip_y {
            (bottom, top)
        } else {
            (top, bottom)
        };
        if upper.rect != Some(upper_rect) {
            upper.rect = Some(upper_rect);
            upper.custom_size = Some(Vec2::new(PLAYER_SPRITE_SIZE.x, upper_height));
        }
        if upper.is_changed() || lower.rect != Some(lower_rect) {
            lower.clone_from(&upper);
            lower.rect = Some(lower_rect);
            lower.custom_size = Some(Vec2::new(PLAYER_SPRITE_SIZE.x, lower_height));
        }

        let waterline = PLAYER_SPRITE_CENTER_Y - WADING_OFFSET * immersion
            + PLAYER_SPRITE_SIZE.y * 0.5 - upper_height;
        upper_transform.set_if_neq(Transform::from_xyz(0.0, waterline + upper_height * 0.5, 0.0));
        // The parent is Y-sorted. Convert the target world depth to a child offset.
        let submerged_depth =
            water_surface_z_at(&physical_world, tile.0) - 0.25 - player.translation.z;
        lower_transform.set_if_neq(Transform::from_xyz(
            0.0,
            waterline - lower_height * 0.5,
            submerged_depth,
        ));
        lower_visibility.set_if_neq(Visibility::Inherited);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk, templates::TemplateCell};
    use bevy::transform::TransformPlugin;

    #[test]
    fn wading_crops_the_current_animation_frame_at_the_water_depth() {
        let mut app = App::new();
        app.add_plugins(TransformPlugin)
            .init_resource::<PhysicalWorld>()
            .init_resource::<Assets<TextureAtlasLayout>>()
            .add_systems(
                PostUpdate,
                (update_player_terrain, update_player_water_sprite)
                    .chain()
                    .before(TransformSystems::Propagate),
            );
        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .insert_chunk(
                IVec2::ZERO,
                Chunk {
                    elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                },
            );
        let root_transform = Transform::from_xyz(8.0, 8.0, 15.0);
        let player = app
            .world_mut()
            .spawn((
                Player,
                root_transform,
                TilePosition(IVec2::ONE),
                StandingOn(TileType::Grass),
                PlayerSpeed(4.0),
                Visibility::Inherited,
            ))
            .id();
        let layout = app
            .world_mut()
            .resource_mut::<Assets<TextureAtlasLayout>>()
            .add(TextureAtlasLayout::from_grid(
                UVec2::new(16, 24),
                2,
                1,
                None,
                None,
            ));
        let sprite = Sprite {
            texture_atlas: Some(TextureAtlas { layout, index: 0 }),
            custom_size: Some(PLAYER_SPRITE_SIZE),
            ..default()
        };
        let upper = app
            .world_mut()
            .spawn((sprite.clone(), ChildOf(player)))
            .id();
        let lower = app
            .world_mut()
            .spawn((sprite, Visibility::Hidden, ChildOf(player)))
            .id();
        app.world_mut().entity_mut(player).insert(PlayerVisuals {
            sprite: upper,
            submerged: lower,
        });
        app.update();
        assert_eq!(app.world().get::<Sprite>(upper).unwrap().rect, None);
        assert_eq!(
            app.world().get::<Visibility>(lower),
            Some(&Visibility::Hidden)
        );

        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .set_tile(IVec2::ZERO, TileType::Water);
        app.update();
        let world = app.world();
        let top = world.get::<Sprite>(upper).unwrap();
        let bottom = world.get::<Sprite>(lower).unwrap();
        let split = 24.0 * WADING_EXPOSED_FRACTION;
        assert_eq!(top.rect, Some(Rect::new(0.0, 0.0, 16.0, split)));
        assert_eq!(bottom.rect, Some(Rect::new(0.0, split, 16.0, 24.0)));
        let upper_translation = world.get::<GlobalTransform>(upper).unwrap().translation();
        let lower_translation = world.get::<GlobalTransform>(lower).unwrap().translation();
        let waterline = root_transform.translation.y + PLAYER_SPRITE_CENTER_Y - WADING_OFFSET
            + PLAYER_SPRITE_SIZE.y * (0.5 - WADING_EXPOSED_FRACTION);
        assert!((upper_translation.y - top.custom_size.unwrap().y * 0.5 - waterline).abs() < 0.001);
        assert!(
            (lower_translation.y + bottom.custom_size.unwrap().y * 0.5 - waterline).abs() < 0.001
        );
        assert_eq!(upper_translation.z, root_transform.translation.z);
        let natural_depth = water_surface_z_at(world.resource::<PhysicalWorld>(), IVec2::ZERO);
        assert_eq!(lower_translation.z, natural_depth - 0.25);
        assert_eq!(world.get::<Visibility>(lower), Some(&Visibility::Inherited));
        assert_eq!(world.get::<PlayerSpeed>(player).unwrap().0, 2.0);

        app.world_mut()
            .get_mut::<Sprite>(upper)
            .unwrap()
            .texture_atlas
            .as_mut()
            .unwrap()
            .index = 1;
        {
            let mut terrain = app.world_mut().resource_mut::<PhysicalWorld>();
            terrain.set_tile(IVec2::ZERO, TileType::Grass);
            terrain.template_preview.insert(
                IVec2::ZERO,
                TemplateCell {
                    water: true,
                    ..default()
                },
            );
        }
        app.update();
        let world = app.world();
        let painted_depth = water_surface_z_at(world.resource::<PhysicalWorld>(), IVec2::ZERO);
        assert!(painted_depth > natural_depth);
        assert_eq!(
            world.get::<GlobalTransform>(lower).unwrap().translation().z,
            painted_depth - 0.25
        );
        assert_eq!(
            world
                .get::<Sprite>(lower)
                .unwrap()
                .texture_atlas
                .as_ref()
                .unwrap()
                .index,
            1
        );

        app.world_mut()
            .resource_mut::<PhysicalWorld>()
            .template_preview
            .clear();
        app.update();
        let world = app.world();
        assert_eq!(world.get::<Transform>(player), Some(&root_transform));
        assert_eq!(world.get::<Sprite>(upper).unwrap().rect, None);
        assert_eq!(
            world.get::<Sprite>(upper).unwrap().custom_size,
            Some(PLAYER_SPRITE_SIZE)
        );
        assert_eq!(world.get::<Visibility>(lower), Some(&Visibility::Hidden));
        assert_eq!(world.get::<PlayerSpeed>(player).unwrap().0, 4.0);
    }
}
