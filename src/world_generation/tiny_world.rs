//! A deterministic feature test map. Biomes are deliberately arranged in
//! patches, independently of the full archipelago's climate/height thresholds.
use bevy::prelude::*;
use std::collections::HashMap;

use super::{
    BiomeType, CHUNK_SIZE, CHUNK_SIZE_USIZE, Chunk, FoliageType, MIN_ELEVATION, PhysicalWorld,
    TileType, WorldGenerationMode,
    elevation::ElevationSmoothing,
    systems::{carve_river_channel, paint_river_banks},
};
use crate::noise::white_noise_2d;

pub(super) const SIZE_TILES: i32 = 128;
const LAND_RADIUS: f32 = 50.0;
const LAKE_CENTER: IVec2 = IVec2::new(14, 10);
const LAKE_RADII: Vec2 = Vec2::new(10.0, 8.0);

fn land_biome(tile: IVec2) -> BiomeType {
    // Rows run south to north; the player starts in the central plains.
    const PATCHES: [[BiomeType; 3]; 3] = [
        [
            BiomeType::DryScrub,
            BiomeType::Forest,
            BiomeType::ScorchedDesert,
        ],
        [BiomeType::Forest, BiomeType::Plains, BiomeType::Desert],
        [BiomeType::Snow, BiomeType::Tundra, BiomeType::Taiga],
    ];
    let band = |value| {
        if value < -16 {
            0
        } else if value >= 16 {
            2
        } else {
            1
        }
    };
    PATCHES[band(tile.y)][band(tile.x)]
}

fn terrain(tile: IVec2) -> (i32, TileType, Option<FoliageType>, BiomeType) {
    let inside = LAND_RADIUS - (tile.as_vec2() + Vec2::splat(0.5)).length();
    let height = (inside * 0.45).ceil().clamp(MIN_ELEVATION as f32, 24.0) as i32;
    if inside <= 0.0 {
        return (height, TileType::Water, None, BiomeType::Ocean);
    }
    if inside < 3.0 {
        return (height, TileType::Sand, None, BiomeType::Beach);
    }
    let biome = land_biome(tile);
    let noise = white_noise_2d(tile.x, tile.y);
    let surface = match biome {
        BiomeType::Desert => TileType::Sand,
        BiomeType::DryScrub => TileType::DryGrass,
        BiomeType::ScorchedDesert => TileType::Stone,
        BiomeType::Snow => TileType::Snow,
        BiomeType::Tundra | BiomeType::Taiga => TileType::TundraGrass,
        BiomeType::Forest if noise < 0.1 => TileType::Dirt,
        BiomeType::Forest if noise < 0.25 => TileType::LushGrass,
        _ => TileType::Grass,
    };
    let foliage = if tile.length_squared() < 36 {
        None // Keep the spawn and nearby demo torches clear.
    } else {
        match biome {
            BiomeType::Forest if noise > 0.9 => Some(if tile.x.rem_euclid(2) == 0 {
                FoliageType::OakTree
            } else {
                FoliageType::BirchTree
            }),
            BiomeType::Forest | BiomeType::Plains if noise > 0.45 => Some(FoliageType::DenseGrass),
            BiomeType::Forest | BiomeType::Plains if noise > 0.4 => Some(FoliageType::PinkFlower),
            BiomeType::Taiga | BiomeType::Snow if noise > 0.9 => Some(FoliageType::SpruceTree),
            BiomeType::Desert | BiomeType::DryScrub if noise > 0.94 => {
                Some(FoliageType::SmallCactus)
            }
            BiomeType::Tundra | BiomeType::DryScrub if noise > 0.75 => Some(FoliageType::DeadGrass),
            BiomeType::ScorchedDesert if noise > 0.9 => Some(FoliageType::Stone),
            _ => None,
        }
    };
    (height, surface, foliage, biome)
}

fn river_path() -> Vec<IVec2> {
    (-52..=36)
        .rev()
        .map(|y| IVec2::new((12.0 + (y as f32 * 0.12).sin() * 6.0).round() as i32, y))
        .collect()
}

pub(super) fn generate(world: &mut PhysicalWorld) {
    let mode = WorldGenerationMode::Debug;
    for index in 0..(mode.chunks_per_axis() as usize).pow(2) {
        let position = mode.chunk_position(index);
        let mut chunk = Chunk {
            elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
        };
        for y in 0..CHUNK_SIZE_USIZE {
            for x in 0..CHUNK_SIZE_USIZE {
                let tile = position * CHUNK_SIZE as i32 + IVec2::new(x as i32, y as i32);
                let (height, surface, foliage, biome) = terrain(tile);
                chunk.elevation[y][x] = height;
                chunk.tiles[y][x] = surface;
                chunk.foliage[y][x] = foliage;
                chunk.biome[y][x] = biome;
            }
        }
        world.insert_chunk(position, chunk);
    }

    let path = river_path();
    carve_river_channel(world, &path, 5);
    let owner = path
        .iter()
        .min_by_key(|tile| (**tile - LAKE_CENTER).length_squared())
        .and_then(|tile| world.river_channel_tiles.get(tile))
        .copied();
    let outlet = LAKE_CENTER + IVec2::new(3, -10);
    let mut lake = HashMap::new();
    for y in -8..=8 {
        for x in -10..=10 {
            let offset = IVec2::new(x, y);
            if (offset.as_vec2() / LAKE_RADII).length_squared() > 1.0 {
                continue;
            }
            let tile = LAKE_CENTER + offset;
            let toward_outlet = (outlet - tile).as_vec2().normalize_or_zero();
            let flow = (-Vec2::Y * 0.35 + toward_outlet * 0.65).normalize_or_zero();
            world.set_biome(tile, BiomeType::River);
            world.set_tile(tile, TileType::Water);
            world.remove_foliage(tile);
            world.seed_river_flow(tile, flow);
            if let Some(owner) = owner {
                world.river_channel_tiles.entry(tile).or_insert(owner);
            }
            lake.insert(tile, flow);
        }
    }
    paint_river_banks(world, &lake);
    let mut smoothing = ElevationSmoothing::new(world);
    while !smoothing.advance_row(world) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn tiny_world_has_all_biomes_clear_spawn_and_constrained_heights() {
        let start = std::time::Instant::now();
        let mut world = PhysicalWorld::default();
        generate(&mut world);
        let generation_time = start.elapsed();
        assert_eq!(world.iter_chunks().len(), 256);
        assert_eq!(world.get_tile(IVec2::ZERO), Some(TileType::Grass));
        assert_eq!(world.get_foliage(IVec2::ZERO), None);
        for biome in [
            BiomeType::Ocean,
            BiomeType::Beach,
            BiomeType::River,
            BiomeType::Plains,
            BiomeType::Forest,
            BiomeType::Desert,
            BiomeType::DryScrub,
            BiomeType::ScorchedDesert,
            BiomeType::Snow,
            BiomeType::Tundra,
            BiomeType::Taiga,
        ] {
            assert!(
                world.iter_chunks().values().any(|chunk| chunk
                    .biome
                    .iter()
                    .flatten()
                    .any(|value| *value == biome)),
                "missing {biome:?}"
            );
        }
        for y in -64..64 {
            for x in -64..64 {
                let tile = IVec2::new(x, y);
                let height = world.get_elevation(tile).unwrap();
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if let Some(neighbor) = world.get_elevation(tile + IVec2::new(dx, dy)) {
                            assert!((height - neighbor).abs() <= 1, "slope at {tile:?}");
                        }
                    }
                }
                if x == -64 || x == 63 || y == -64 || y == 63 {
                    assert_eq!(world.get_biome(tile), Some(BiomeType::Ocean));
                }
            }
        }
        eprintln!("Tiny world terrain and water: {generation_time:?}");
    }

    #[test]
    fn tiny_world_lake_connects_to_the_river_and_ocean_with_valid_flow() {
        let mut world = PhysicalWorld::default();
        generate(&mut world);
        assert_eq!(world.get_biome(LAKE_CENTER), Some(BiomeType::River));
        let mut seen = HashSet::from([LAKE_CENTER]);
        let mut pending = VecDeque::from([LAKE_CENTER]);
        while let Some(tile) = pending.pop_front() {
            for offset in [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y] {
                let next = tile + offset;
                if world.get_tile(next) == Some(TileType::Water) && seen.insert(next) {
                    pending.push_back(next);
                }
            }
        }
        assert!(
            seen.contains(&river_path()[0]),
            "lake must reach the headwaters"
        );
        assert!(
            seen.contains(&IVec2::new(0, -63)),
            "river must reach open ocean"
        );
        let lake_cells = seen
            .iter()
            .filter(|tile| ((**tile - LAKE_CENTER).as_vec2() / LAKE_RADII).length_squared() <= 1.0)
            .count();
        assert!(
            lake_cells > 200,
            "the lake must be broader than its channel"
        );
        for index in 0..256 {
            world.generate_water_flow_chunk(WorldGenerationMode::Debug.chunk_position(index));
        }
        let mut moving = 0;
        for tile in seen {
            for velocity in world.get_water_flow(tile).unwrap().into_iter().flatten() {
                assert!(velocity.is_finite());
                moving += usize::from(velocity.length_squared() > 0.0);
            }
            assert_eq!(world.get_foliage(tile), None);
        }
        assert!(moving > 0);
    }

    #[test]
    fn debug_world_is_opt_in_and_uses_centered_chunk_coordinates() {
        assert_eq!(
            WorldGenerationMode::from_args(["game"]),
            WorldGenerationMode::Archipelago
        );
        let mode = WorldGenerationMode::from_args(["game", "--debug-world"]);
        assert_eq!(mode, WorldGenerationMode::Debug);
        assert_eq!(mode.chunk_position(0), IVec2::splat(-8));
        assert_eq!(mode.chunk_position(255), IVec2::splat(7));
        assert_eq!(WorldGenerationMode::Archipelago.chunks_per_axis(), 512);
    }
}
