//! Placement of the demonstration animals; species definitions live separately.
use super::{bear, behavior::nearby_open, deer, pathfinding::*};
use crate::{
    daycycle::DayCycle,
    foliage::BerryGrowth,
    physics::PhysicalTranslation,
    player::Player,
    tile_entities::TilePos,
    world_control::world_to_int_tile,
    world_generation::{PhysicalWorld, TileType},
    world_rendering::DirtyFoliageUpdate,
};
use bevy::prelude::*;
use std::collections::HashSet;

pub fn spawn_demo_creatures(
    mut commands: Commands,
    mut spawned: Local<bool>,
    assets: Res<AssetServer>,
    mut world: ResMut<PhysicalWorld>,
    clock: Res<DayCycle>,
    player: Query<&PhysicalTranslation, With<Player>>,
    tiles: Query<&TilePos>,
    mut foliage_updates: MessageWriter<DirtyFoliageUpdate>,
) {
    if *spawned {
        return;
    }
    let Ok(player) = player.single() else {
        return;
    };
    let deer_definition = deer::definition();
    let bear_definition = bear::definition();
    let mut blocked: HashSet<_> = tiles.iter().map(|p| p.0).collect();
    let origin = world_to_int_tile(player.0);
    let Some(deer_tile) = nearby_open(&world, &blocked, origin + IVec2::new(3, 0), 8) else {
        return;
    };

    // Prefer a reachable ripe natural bush, keeping the demonstration near spawn.
    let mut fruit: Vec<_> = (-20..=20)
        .flat_map(|y| (-20..=20).map(move |x| IVec2::new(x, y)))
        .filter(|offset| offset.length_squared() <= 20 * 20)
        .map(|offset| origin + offset)
        .filter(|&tile| world.berry_growth(tile).is_some_and(|growth| growth.is_ripe(clock.day)))
        .collect();
    fruit.sort_by_key(|p| ((p - origin).length_squared(), p.x, p.y));
    let mut found_fruit = false;
    for tile in fruit {
        let search = find_path(
            &world,
            &blocked,
            deer_tile,
            &DIRECTIONS.map(|d| tile + d),
            deer_definition.behavior.water_avoidance,
        );
        if !search.tiles.is_empty() {
            found_fruit = true;
            break;
        }
    }
    if !found_fruit {
        let mut candidates: Vec<_> = (-6..=6)
            .flat_map(|y| (-6..=6).map(move |x| deer_tile + IVec2::new(x, y)))
            .collect();
        candidates.sort_by_key(|p| ((p - deer_tile).length_squared(), p.x, p.y));
        for tile in candidates {
            if (tile - deer_tile).length_squared() < 9
                || world.get_tile(tile) == Some(TileType::Water)
                || world.get_foliage(tile).is_some()
                || world.has_template_at(tile)
                || !walkable(&world, &blocked, tile)
            {
                continue;
            }
            let mut with_bush = blocked.clone();
            with_bush.insert(tile);
            if !find_path(
                &world,
                &with_bush,
                deer_tile,
                &DIRECTIONS.map(|d| tile + d),
                deer_definition.behavior.water_avoidance,
            )
            .tiles
            .is_empty()
            {
                world.set_berry_bush(tile, BerryGrowth::mature(clock.day));
                foliage_updates.write(DirtyFoliageUpdate(tile));
                blocked.insert(tile);
                break;
            }
        }
    }

    deer_definition.spawn(&mut commands, &assets, deer_tile);
    // Keep the bear outside the initial wary radius, on connected land.
    let mut bear_candidates: Vec<_> = (-24..=24)
        .flat_map(|y| (-24..=24).map(move |x| deer_tile + IVec2::new(x, y)))
        .filter(|p| {
            let d = (*p - deer_tile).length_squared();
            (16 * 16..=24 * 24).contains(&d)
        })
        .collect();
    bear_candidates.sort_by_key(|p| {
        (
            ((*p - deer_tile) - IVec2::new(20, 0)).length_squared(),
            p.x,
            p.y,
        )
    });
    let bear_tile = bear_candidates
        .into_iter()
        .find(|&p| {
            walkable(&world, &blocked, p)
                && world.get_tile(p) != Some(TileType::Water)
                && !find_path(
                    &world,
                    &blocked,
                    deer_tile,
                    &[p],
                    bear_definition.behavior.water_avoidance,
                )
                .tiles
                .is_empty()
        })
        .or_else(|| {
            // Small islands may not have land at the preferred separation.
            (-12..=12)
                .flat_map(|y| (-12..=12).map(move |x| deer_tile + IVec2::new(x, y)))
                .find(|&p| {
                    (p - deer_tile).length_squared() >= 16
                        && walkable(&world, &blocked, p)
                        && world.get_tile(p) != Some(TileType::Water)
                        && !find_path(
                            &world,
                            &blocked,
                            deer_tile,
                            &[p],
                            bear_definition.behavior.water_avoidance,
                        )
                        .tiles
                        .is_empty()
                })
        });
    if let Some(tile) = bear_tile {
        bear_definition.spawn(&mut commands, &assets, tile);
    }
    *spawned = true;
}
