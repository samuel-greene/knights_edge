use bevy::{audio, prelude::*, sprite::Anchor};
use bevy_spritesheet_animation::prelude::*;
use bevy_light_2d::prelude::*;

pub mod player_camera;
pub mod player_ui;
pub mod player_movement_physics;

use player_camera::*;

use crate::{
    graphics::{animations::{AnimationState, DirectionalAnimationSet, FacingDirection}, fade_effect::Sight, shadow::Shadow}, inventory::Inventory, physics, world_control::{TILE_SIZE, TileType, world_to_int_tile}, world_generation::PhysicalWorld, world_rendering::YSort
};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app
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
                        player_movement_physics::accumulate_player_input,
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
            .add_systems(Update, (
                player_camera::update_camera,
                player_camera::handle_camera_zoom,
                update_running_sounds,
                update_player_tile_position,
                update_player_standing_on,
                water_effects,
                player_ui::update_notification_ui,
                player_ui::update_health_ui,
                player_ui::update_hotbar_slots_ui,
                player_ui::update_selected_item_ui,
                player_ui::update_inventory_modal_ui,
                player_ui::handle_hotbar_slot_clicks,
                player_ui::toggle_inventory_modal,
            ));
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
) {
    let image = asset_server.load("animations/player/player_sheet.png");
    let spritesheet = Spritesheet::new(&image, 6, 24);

    // --- IDLE ANIMATIONS ---
    let idle_down = animations.add(spritesheet.create_animation().add_row(0).build());
    let idle_up = animations.add(spritesheet.create_animation().add_row(1).build());
    let idle_right = animations.add(spritesheet.create_animation().add_row(2).build());
    let idle_left = animations.add(spritesheet.create_animation().add_row(3).build());

    // --- WALK ANIMATIONS ---
    let walk_down = animations.add(spritesheet.create_animation().add_row(4).build());
    let walk_up = animations.add(spritesheet.create_animation().add_row(5).build());
    let walk_right = animations.add(spritesheet.create_animation().add_row(6).build());
    let walk_left = animations.add(spritesheet.create_animation().add_row(7).build());
   
    // --- RUN ANIMATIONS ---
    let run_down = animations.add(spritesheet.create_animation().add_row(4).build());
    let run_up = animations.add(spritesheet.create_animation().add_row(5).build());
    let run_right = animations.add(spritesheet.create_animation().add_row(6).build());
    let run_left = animations.add(spritesheet.create_animation().add_row(7).build());

    let animation_set = DirectionalAnimationSet {
        idle_down: idle_down.clone(),
        idle_up,
        idle_right,
        idle_left,
        walk_down,
        walk_up,
        walk_right,
        walk_left,
        run_down,
        run_up,
        run_right,
        run_left,
    };

    let mut sprite = spritesheet.with_size_hint(288,1152).sprite(&mut atlas_layouts);
    sprite.custom_size = Some(Vec2::splat(4. * TILE_SIZE));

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
        Anchor(Vec2 { x: 0.0, y: -0.17 }),
        Transform::from_xyz(0.0, 0.0, 5.0),
        
        physics::PhysicsObject,
        player_movement_physics::PlayerController,
        
        animation_set,
        AnimationState::Locomotion,
    ));

    e.insert((
        FacingDirection::South,
        Shadow(Vec2::new(0., 4.)),
        StandingOn(TileType::Water),
        TilePosition(ivec2(0, 0)),
        PlayerSpeed(8.0),
        IsSprinting(false),
        IsMoving(false),
        Health::new(75.0, 100.0),
        AttackCooldown(Timer::from_seconds(0.35, TimerMode::Once)),
        Sight { distance: 4.5 },
        Inventory::default().with_capacity(10),
        // Equipment::default()
    ));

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
