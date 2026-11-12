use bevy::{audio, prelude::*, sprite::Anchor};
use bevy_spritesheet_animation::prelude::*;

pub mod player_camera;
pub mod player_ui;
pub mod player_movement_physics;

use player_camera::*;

use crate::{
    graphics::{animations::{AnimationState, DirectionalAnimationSet, FacingDirection}, fade_effect::Sight, reflection::{PlayerWaterReflections, create_reflection_quad}, shadow::Shadow}, inventory::Inventory, physics, world_control::{TILE_SIZE, TileType, world_to_int_tile}, world_generation::PhysicalWorld, world_rendering::{YSort, YSortOffset}
};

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
                player_ui::handle_item_dial_input.after(bevy::input::InputSystems),
            )
            .add_systems(Update, (
                player_camera::update_camera,
                update_running_sounds,
                update_player_tile_position,
                update_player_standing_on,
                water_effects,
                player_ui::update_player_health_bar,
            ))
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
    sprite.custom_size = Some(Vec2::new(TILE_SIZE, 2. * TILE_SIZE));

    // Create an entity dedicated to playing our background sounds
    commands.spawn((
        AudioPlayer::new(asset_server.load("sounds/forest_ambient.wav")),
        PlaybackSettings::LOOP.with_volume(audio::Volume::Linear(0.15)),
    ));

    // Create an entity dedicated to playing our background music
    commands.spawn((
        AudioPlayer::new(asset_server.load("sounds/field_theme.wav")),
        PlaybackSettings::LOOP.with_volume(audio::Volume::Linear(0.2)),
    ));

    // --- Player entity ---
    let mut e = commands.spawn((
        Player,
        AudioPlayer::new(asset_server.load("sounds/grass_running.wav")),
        PlaybackSettings::LOOP.with_volume(audio::Volume::Linear(1.0)),

        SpatialListener::new(0.5),
        sprite,

        SpritesheetAnimation::new(idle_down), // Default starting animation
        YSort,
        YSortOffset(-0.5),
        Anchor(Vec2 { x: 0.0, y: -0.40 }),
        Transform::from_xyz(0.0, 0.0, 5.0),
        
        physics::PhysicsObject,
        player_movement_physics::PlayerController,
        
        animation_set,
        AnimationState::Locomotion,
    ));

    e.insert((
        FacingDirection::South,
        Shadow(Vec2::new(-0.5, 4.2)),
        StandingOn(TileType::Water),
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

    // The player is reflected only while standing in water. Its material gets the
    // current atlas cell every frame, so walking animations stay in sync.
    let player_entity = e.id();
    drop(e);
    commands.entity(player_entity).insert(PlayerWaterReflections {
        // Water pieces are scaled unit quads, avoiding a new mesh every frame.
        mesh: meshes.add(create_reflection_quad(Vec2::ONE)),
        tiles: Vec::new(),
        entities: Vec::new(),
    });

    spawn_player_camera(commands);
}

fn update_running_sounds(
    player: Single<(&IsMoving, &AudioSink), With<Player>>
) {
    let (is_moving, sink) = player.into_inner();

    if is_moving.0 { sink.play(); }
    else { sink.pause(); }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandingOn(pub TileType);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePosition(pub IVec2);

fn update_player_standing_on(
    player_query: Query<(&TilePosition, &mut StandingOn), With<Player>>,
    physical_world: Res<PhysicalWorld>,
) {
    for (tile_pos, mut current_tile) in player_query {
        let actual_kind = physical_world.get_tile(tile_pos.0);

        if actual_kind.is_some() {
            if current_tile.0 != actual_kind.unwrap() {
                current_tile.0 = actual_kind.unwrap();
            }
        }
    }
}

fn update_player_tile_position(
    player_query: Query<(&Transform, &mut TilePosition), With<Player>>,
) {
    for (transform, mut current_tile) in player_query {
        let tile_pos = world_to_int_tile(transform.translation.xy());
        
        if current_tile.0 != tile_pos {
            current_tile.0 = tile_pos;
        }
    }
}

/// A deterministic state component for sprinting. 
/// If an entity has this and it is set to `true`, they will play running animations while moving.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct IsSprinting(pub bool);

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct IsMoving(pub bool);

fn water_effects(
    player_query: Query<(&mut PlayerSpeed, &StandingOn), With<Player>>
) {
    for (mut speed, standing_on) in player_query {
        if standing_on.0 == TileType::Water {
            speed.0 = 2.0;
        } else {
            speed.0 = 4.0;
        }
    }
}
