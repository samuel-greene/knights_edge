//! Shared spawn interface. Species modules supply the settings and schedule.
use bevy::{prelude::*, sprite::Anchor};

use super::{
    ai::*,
    animation::{AnimalAnimationPlayer, AnimalAnimationSet},
    behavior::{CreatureStateLabel, Navigation},
};
use crate::{graphics::shadow::Shadow, physics::PhysicalTranslation, world_control::tile_to_world, world_rendering::YSort};

#[derive(Component, Debug, Clone)]
pub struct BehaviorSettings {
    pub walk_speed: f32,
    pub flee_speed: f32,
    /// Extra cost per water tile: 0 treats water like land, 8 makes it cost 9.
    pub water_avoidance: f32,
    pub forage_radius: f32,
    pub harvest_seconds: f32,
    pub hunt_radius: f32,
}

impl Default for BehaviorSettings {
    fn default() -> Self {
        Self {
            walk_speed: 24.0,
            flee_speed: 64.0,
            water_avoidance: 8.0,
            forage_radius: 384.0,
            harvest_seconds: 1.25,
            hunt_radius: 640.0,
        }
    }
}

pub struct CreatureAppearance {
    pub movement_dust: Option<crate::graphics::particle_effects::MovementDustEmitter>,
    pub animations: Option<&'static AnimalAnimationSet>,
    pub image: &'static str,
    pub size: f32,
    pub tint: Color,
    pub label_tint: Color,
    pub label_height: f32,
}

impl Default for CreatureAppearance {
    fn default() -> Self {
        Self {
            movement_dust: None,
            animations: None,
            image: "unknown_asset.png",
            size: 16.0,
            tint: Color::WHITE,
            label_tint: Color::WHITE,
            label_height: 23.0,
        }
    }
}

pub struct CreatureDefinition {
    pub name: &'static str,
    pub ai: CreatureAi,
    pub schedule: DailySchedule,
    pub behavior: BehaviorSettings,
    pub appearance: CreatureAppearance,
    pub predator: Option<Predator>,
    pub sprite_anchor: Anchor
}

impl CreatureDefinition {
    pub fn spawn(self, commands: &mut Commands, assets: &AssetServer, tile: IVec2) -> Entity {
        let entity = commands
            .spawn((
                Name::new(self.name),
                self.ai,
                self.schedule,
                self.behavior,
                PhysicalTranslation(tile_to_world(tile)),
                Navigation::default(),
                Sprite {
                    image: assets.load(self.appearance.image),
                    custom_size: Some(self.appearance.animations.map_or(
                        Vec2::splat(self.appearance.size),
                        |set| {
                            set.frame_size.as_vec2()
                                * (self.appearance.size / set.frame_size.y as f32)
                        },
                    )),
                    color: self.appearance.tint,
                    ..default()
                },
                self.sprite_anchor,
                Transform::from_translation(tile_to_world(tile).extend(0.0)),
                Shadow(Vec2::new(0.0, 4.0)),
                YSort,
            ))
            .id();
        if let Some(predator) = self.predator {
            commands.entity(entity).insert(predator);
        }
        if let Some(emitter) = self.appearance.movement_dust {
            commands.entity(entity).insert(emitter);
        }
        if let Some(animations) = self.appearance.animations {
            commands
                .entity(entity)
                .insert(AnimalAnimationPlayer::new(animations));
        }
        commands.entity(entity).with_children(|parent| {
            parent.spawn((
                CreatureStateLabel(entity),
                Text2d::new(self.name),
                TextFont {
                    font_size: FontSize::Px(4.0),
                    ..default()
                },
                TextColor(self.appearance.label_tint),
                Transform::from_xyz(0.0, self.appearance.label_height, 20.0),
            ));
        });
        entity
    }
}
