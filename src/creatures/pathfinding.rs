//! Bounded, four-way A* on the physical terrain grid.
use std::collections::{BinaryHeap, HashMap, HashSet};

use bevy::prelude::*;

use crate::world_generation::{FoliageType, PhysicalWorld, TileType};

pub const DIRECTIONS: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];
const MAX_EXPANSIONS: usize = 4096;
const SEARCH_RADIUS: i32 = 48;

#[derive(Debug, Clone, Copy)]
struct SearchNode {
    priority: f32,
    cost: f32,
    tile: IVec2,
}

impl PartialEq for SearchNode {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for SearchNode {}
impl PartialOrd for SearchNode {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for SearchNode {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // BinaryHeap is a max heap: reverse cost so the cheapest route wins.
        other
            .priority
            .total_cmp(&self.priority)
            .then_with(|| other.cost.total_cmp(&self.cost))
            .then(self.tile.x.cmp(&other.tile.x))
            .then(self.tile.y.cmp(&other.tile.y))
    }
}

pub fn walkable(world: &PhysicalWorld, blocked: &HashSet<IVec2>, tile: IVec2) -> bool {
    world.get_tile(tile).is_some()
        && !blocked.contains(&tile)
        && !matches!(
            world.get_foliage(tile),
            Some(
                FoliageType::BirchTree
                    | FoliageType::OakTree
                    | FoliageType::SpruceTree
                    | FoliageType::Stone
                    | FoliageType::SmallCactus
                    | FoliageType::BerryBush
            )
        )
}

pub fn can_step(world: &PhysicalWorld, blocked: &HashSet<IVec2>, from: IVec2, to: IVec2) -> bool {
    walkable(world, blocked, to)
        && world
            .get_elevation(from)
            .zip(world.get_elevation(to))
            .is_some_and(|(a, b)| a.abs_diff(b) <= 1)
}

#[derive(Debug, Default)]
pub struct PathSearch {
    /// Includes the starting tile so movement first aligns with its center.
    pub tiles: Vec<IVec2>,
    pub expanded: usize,
    pub limited: bool,
}

pub fn find_path(
    world: &PhysicalWorld,
    blocked: &HashSet<IVec2>,
    start: IVec2,
    goals: &[IVec2],
    water_avoidance: f32,
) -> PathSearch {
    let goals: Vec<_> = goals
        .iter()
        .copied()
        .filter(|&p| walkable(world, blocked, p))
        .collect();
    let mut result = PathSearch::default();
    if goals.is_empty() || !walkable(world, blocked, start) {
        return result;
    }
    let heuristic = |tile: IVec2| {
        goals
            .iter()
            .map(|goal| (tile - *goal).abs().element_sum())
            .min()
            .unwrap() as f32
    };
    let mut frontier = BinaryHeap::new();
    let mut cost = HashMap::from([(start, 0.0)]);
    let mut parents = HashMap::new();
    frontier.push(SearchNode {
        priority: heuristic(start),
        cost: 0.0,
        tile: start,
    });
    while let Some(SearchNode {
        cost: distance,
        tile,
        ..
    }) = frontier.pop()
    {
        if cost.get(&tile) != Some(&distance) {
            continue;
        }
        if goals.contains(&tile) {
            result.tiles.push(tile);
            let mut cursor = tile;
            while let Some(&previous) = parents.get(&cursor) {
                result.tiles.push(previous);
                cursor = previous;
            }
            result.tiles.reverse();
            return result;
        }
        if result.expanded >= MAX_EXPANSIONS {
            result.limited = true;
            return result;
        }
        result.expanded += 1;
        for direction in DIRECTIONS {
            let next = tile + direction;
            if (next - start).abs().max_element() > SEARCH_RADIUS
                || !can_step(world, blocked, tile, next)
            {
                continue;
            }
            let water_cost = if world.get_tile(next) == Some(TileType::Water) {
                water_avoidance.max(0.0)
            } else {
                0.0
            };
            let next_cost = distance + 1.0 + water_cost;
            if cost.get(&next).is_none_or(|&old| next_cost < old) {
                parents.insert(next, tile);
                cost.insert(next, next_cost);
                frontier.push(SearchNode {
                    priority: next_cost + heuristic(next),
                    cost: next_cost,
                    tile: next,
                });
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk};

    fn world() -> PhysicalWorld {
        let mut world = PhysicalWorld::default();
        world.insert_chunk(
            IVec2::ZERO,
            Chunk {
                elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            },
        );
        world
    }

    #[test]
    fn routes_around_water_and_objects_without_diagonal_corner_cutting() {
        let mut world = world();
        world.set_tile(IVec2::new(2, 1), TileType::Water);
        let blocked = HashSet::from([IVec2::new(2, 2)]);
        let path = find_path(&world, &blocked, IVec2::new(1, 1), &[IVec2::new(3, 1)], 8.0);
        assert_eq!(path.tiles.first(), Some(&IVec2::new(1, 1)));
        assert_eq!(path.tiles.last(), Some(&IVec2::new(3, 1)));
        assert!(path.tiles.len() > 3);
        for pair in path.tiles.windows(2) {
            assert_eq!((pair[1] - pair[0]).abs().element_sum(), 1);
            assert!(can_step(&world, &blocked, pair[0], pair[1]));
        }
    }

    #[test]
    fn scalar_selects_water_shortcut_or_dry_detour() {
        let mut world = world();
        world.set_tile(IVec2::new(2, 1), TileType::Water);
        let start = IVec2::new(1, 1);
        let goals = [IVec2::new(3, 1)];
        let shortcut = find_path(&world, &HashSet::new(), start, &goals, 0.0);
        let detour = find_path(&world, &HashSet::new(), start, &goals, 8.0);
        assert_eq!(shortcut.tiles.len(), 3);
        assert!(shortcut.tiles.contains(&IVec2::new(2, 1)));
        assert!(detour.tiles.len() > shortcut.tiles.len());
        assert!(!detour.tiles.contains(&IVec2::new(2, 1)));
    }

    #[test]
    fn required_water_crossing_is_allowed_even_with_high_avoidance() {
        let mut world = world();
        for y in 0..CHUNK_SIZE_USIZE {
            world.set_tile(IVec2::new(2, y as i32), TileType::Water);
        }
        let path = find_path(
            &world,
            &HashSet::new(),
            IVec2::ONE,
            &[IVec2::new(3, 1)],
            100.0,
        );
        assert_eq!(path.tiles.last(), Some(&IVec2::new(3, 1)));
        assert!(
            path.tiles
                .iter()
                .any(|&p| world.get_tile(p) == Some(TileType::Water))
        );
        assert!(path.tiles.windows(2).all(|pair| can_step(
            &world,
            &HashSet::new(),
            pair[0],
            pair[1]
        )));
    }

    #[test]
    fn unreachable_and_unloaded_targets_return_no_route() {
        let world = world();
        let target = IVec2::new(3, 3);
        let blocked: HashSet<_> = DIRECTIONS.map(|d| target + d).into_iter().collect();
        assert!(
            find_path(&world, &blocked, IVec2::ONE, &[target], 8.0)
                .tiles
                .is_empty()
        );
        assert!(
            find_path(
                &world,
                &HashSet::new(),
                IVec2::ONE,
                &[IVec2::splat(-10)],
                8.0
            )
            .tiles
            .is_empty()
        );
    }
}
