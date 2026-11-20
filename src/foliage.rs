use std::path::Path;

use bevy::prelude::*;

use crate::{
    daycycle::DayCycle,
    inventory::{ActionNotification, ItemType, spawn_ground_item},
    noise::white_noise_2d,
    player::Player,
    tile_entities::{Interactable, TilePos, TriggerInteractionEvent},
    world_generation::{FoliageType, PhysicalWorld},
};

const BERRY_SPRITES: [&str; 6] = [
    "textures/berry_bush/stage_1.png",
    "textures/berry_bush/stage_2.png",
    "textures/berry_bush/stage_3.png",
    "textures/berry_bush/stage_4.png",
    "textures/berry_bush/adult_bare.png",
    "textures/berry_bush/adult_fruit.png",
];
const BERRIES_PER_HARVEST: usize = 3;

#[derive(Clone, Copy)]
pub(crate) enum BerryGrowth {
    Growing {
        planted_on: u32,
        starting_age: u32,
        ripe_on: u32,
    },
    Regrowing {
        ripe_on: u32,
    },
}

impl BerryGrowth {
    pub fn planted(tile: IVec2, day: u32) -> Self {
        Self::with_age(tile, day, 0)
    }

    pub fn wild(tile: IVec2) -> Self {
        let starting_age =
            (white_noise_2d(tile.x.wrapping_sub(173), tile.y.wrapping_add(307)) * 14.0) as u32;
        Self::with_age(tile, 0, starting_age)
    }

    pub fn mature(day: u32) -> Self {
        Self::Regrowing { ripe_on: day }
    }

    fn with_age(tile: IVec2, day: u32, starting_age: u32) -> Self {
        let first_fruit =
            9 + (white_noise_2d(tile.x.wrapping_add(211), tile.y.wrapping_sub(97)) * 3.0) as u32;
        Self::Growing {
            planted_on: day,
            starting_age,
            ripe_on: day.saturating_add(first_fruit.saturating_sub(starting_age)),
        }
    }

    fn after_harvest(tile: IVec2, day: u32) -> Self {
        let regrowth =
            1 + (white_noise_2d(tile.x.wrapping_sub(401), tile.y.wrapping_add(73)) * 3.0) as u32;
        Self::Regrowing {
            ripe_on: day.saturating_add(regrowth),
        }
    }

    pub fn ripe_on(self) -> u32 {
        match self {
            Self::Growing { ripe_on, .. } | Self::Regrowing { ripe_on } => ripe_on,
        }
    }

    pub fn is_ripe(self, day: u32) -> bool {
        day >= self.ripe_on()
    }

    pub fn sprite_index(self, day: u32) -> usize {
        if self.is_ripe(day) {
            return 5;
        }
        let Self::Growing {
            planted_on,
            starting_age,
            ..
        } = self
        else {
            return 4;
        };
        match day.saturating_sub(planted_on).saturating_add(starting_age) {
            0..=2 => 0,
            3..=4 => 1,
            5..=7 => 2,
            8..=9 => 3,
            _ => 4,
        }
    }
}

pub(crate) fn berry_sprite(assets: &AssetServer, stage: usize) -> Handle<Image> {
    let path = BERRY_SPRITES[stage];
    if Path::new("assets").join(path).is_file() {
        assets.load(path)
    } else {
        assets.load("textures/dense_grass/dense_grass_short.png")
    }
}

pub(crate) fn update_berry_bush_growth(
    day: Res<DayCycle>,
    world: Res<PhysicalWorld>,
    assets: Res<AssetServer>,
    mut stage_images: Local<Option<[Handle<Image>; BERRY_SPRITES.len()]>>,
    mut foliage: Query<(&FoliageType, &TilePos, &mut Sprite)>,
) {
    for (kind, tile, mut sprite) in &mut foliage {
        if *kind != FoliageType::BerryBush {
            continue;
        }
        let Some(growth) = world.berry_growth(tile.0) else {
            continue;
        };
        let images = stage_images
            .get_or_insert_with(|| std::array::from_fn(|stage| berry_sprite(&assets, stage)));
        let image = &images[growth.sprite_index(day.day)];
        if sprite.image != *image {
            sprite.image = image.clone();
        }
    }
}

pub(crate) fn harvest_berry_bushes(
    mut events: MessageReader<TriggerInteractionEvent>,
    day: Res<DayCycle>,
    assets: Res<AssetServer>,
    mut world: ResMut<PhysicalWorld>,
    mut notification: ResMut<ActionNotification>,
    mut foliage: Query<(&FoliageType, &TilePos, &Transform, &mut Sprite), With<Interactable>>,
    players: Query<(), With<Player>>,
    mut commands: Commands,
) {
    for event in events.read() {
        let Ok((FoliageType::BerryBush, tile, transform, mut sprite)) =
            foliage.get_mut(event.entity)
        else {
            continue;
        };
        let Some(growth) = world.berry_growth(tile.0) else {
            continue;
        };
        let is_player = players.contains(event.interactor);
        if !growth.is_ripe(day.day) {
            if is_player {
                let remaining = growth.ripe_on() - day.day;
                notification.notify(format!(
                    "Berry bush is growing ({remaining} day(s) to fruit)."
                ));
            }
            continue;
        }

        let regrowth = BerryGrowth::after_harvest(tile.0, day.day);
        world.set_berry_bush(tile.0, regrowth);
        sprite.image = berry_sprite(&assets, regrowth.sprite_index(day.day));
        spawn_ground_item(
            &mut commands,
            &assets,
            ItemType::Berry,
            BERRIES_PER_HARVEST,
            transform.translation.xy(),
            0.0,
        );
        if is_player {
            let remaining = regrowth.ripe_on().saturating_sub(day.day);
            notification.notify(format!(
                "Harvested {BERRIES_PER_HARVEST} berries! Regrows in {remaining} day(s)."
            ));
        }
    }
}
