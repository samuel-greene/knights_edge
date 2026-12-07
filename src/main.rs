use bevy::{prelude::*, window::PresentMode, winit::WinitSettings};
use bevy_inspector_egui::{bevy_egui::EguiPlugin};
use bevy_light_2d::plugin::Light2dPlugin;
use bevy_spritesheet_animation::plugin::SpritesheetAnimationPlugin;

mod world_generation;
mod world_rendering;
mod graphics;
mod assets;
mod player;
mod noise;
mod physics;
mod world_control;
mod world_editor;
mod debug;
mod tile_entities;
mod foliage;
mod inventory;
mod minimap;
mod daycycle;
mod creatures;
mod common;
mod sound;

use graphics::*;

fn main() {
    if std::env::args().any(|arg| arg == "--creature-ai-prototype") {
        creatures::ai_prototype::run();
        return;
    }
    App::new()
        .add_plugins((
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: String::from("Knights Edge"),
                        present_mode: PresentMode::Fifo,
                        ..Default::default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest())
                .set(AssetPlugin {
                    watch_for_changes_override: Some(true),
                    ..Default::default()
                }),
            SpritesheetAnimationPlugin,
            EguiPlugin::default(),
            // WorldInspectorPlugin::new(),
            Light2dPlugin
        ))
        // .add_plugins(Light2dPlugin)
        .insert_resource(WinitSettings::continuous())
        .insert_resource(world_generation::WorldGenerationMode::from_args(std::env::args()))
        .add_plugins((
            noise::NoisePlugin,
            animations::AnimationPlugin,
            player::PlayerPlugin,
            graphics::GraphicsPlugin,
            physics::PhysicsPlugin,
            world_generation::WorldGenerationPlugin,
            world_rendering::WorldRenderingPlugin,
            world_control::WorldControlPlugin,
            debug::DebugPlugin,
            tile_entities::TileEntityPlugin,
            inventory::InventoryPlugin,
            minimap::MinimapPlugin,
            daycycle::DayCyclePlugin,
            creatures::CreaturePlugin,
            creatures::CreatureWorldPlugin
        ))
        .add_plugins((world_editor::WorldEditorPlugin, sound::SoundPlugin))
        .run();
}
