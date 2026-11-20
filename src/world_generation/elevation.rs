use bevy::prelude::*;

use super::{CHUNK_SIZE, CHUNK_SIZE_USIZE, PhysicalWorld};

/// Two directional sweeps enforce a one-level limit in all eight directions.
/// Land is only lowered (to at least 1), and ocean is only raised (to at most 0),
/// preserving the coastline. Work advances one row at a time during loading.
#[derive(Resource)]
pub(super) struct ElevationSmoothing {
    origin: IVec2,
    width: usize,
    height: usize,
    elevations: Vec<i32>,
    step: usize,
}

impl ElevationSmoothing {
    pub fn new(world: &PhysicalWorld) -> Self {
        let mut minimum = IVec2::splat(i32::MAX);
        let mut maximum = IVec2::splat(i32::MIN);
        for &position in world.chunks.keys() {
            minimum = minimum.min(position);
            maximum = maximum.max(position);
        }
        let size = if world.chunks.is_empty() {
            IVec2::ZERO
        } else {
            (maximum - minimum + IVec2::ONE) * CHUNK_SIZE as i32
        };
        Self {
            origin: if world.chunks.is_empty() {
                IVec2::ZERO
            } else {
                minimum * CHUNK_SIZE as i32
            },
            width: size.x as usize,
            height: size.y as usize,
            elevations: vec![0; (size.x as usize) * (size.y as usize)],
            step: 0,
        }
    }

    /// Returns true when collection, both sweeps, and copying back are complete.
    pub fn advance_row(&mut self, world: &mut PhysicalWorld) -> bool {
        if self.step >= self.height * 4 {
            return true;
        }
        let pass = self.step / self.height;
        let row = self.step % self.height;
        let y = if pass == 2 {
            self.height - 1 - row
        } else {
            row
        };
        match pass {
            0 | 3 => {
                let tile_y = self.origin.y + y as i32;
                for x in (0..self.width).step_by(CHUNK_SIZE_USIZE) {
                    let tile = IVec2::new(self.origin.x + x as i32, tile_y);
                    let position = tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
                    let local_y = tile_y.rem_euclid(CHUNK_SIZE as i32) as usize;
                    if let Some(chunk) = world.chunks.get_mut(&position) {
                        let row_data =
                            &mut self.elevations[y * self.width + x..][..CHUNK_SIZE_USIZE];
                        if pass == 0 {
                            row_data.copy_from_slice(&chunk.elevation[local_y]);
                        } else {
                            chunk.elevation[local_y].copy_from_slice(row_data);
                        }
                    }
                }
            }
            1 => {
                for x in 0..self.width {
                    self.limit_tile(x, y, &[(-1, 0), (-1, -1), (0, -1), (1, -1)]);
                }
            }
            2 => {
                for x in (0..self.width).rev() {
                    self.limit_tile(x, y, &[(1, 0), (1, 1), (0, 1), (-1, 1)]);
                }
            }
            _ => unreachable!(),
        }
        self.step += 1;
        self.step == self.height * 4
    }

    fn limit_tile(&mut self, x: usize, y: usize, neighbors: &[(i32, i32)]) {
        let index = y * self.width + x;
        let mut elevation = self.elevations[index];
        for &(dx, dy) in neighbors {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= self.width as i32 || ny >= self.height as i32 {
                continue;
            }
            let neighbor = self.elevations[ny as usize * self.width + nx as usize];
            elevation = if elevation > 0 {
                elevation.min(neighbor.saturating_add(1).max(1))
            } else {
                elevation.max(neighbor.saturating_sub(1).min(0))
            };
        }
        self.elevations[index] = elevation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, Chunk, TileType};

    fn make_world(height: impl Fn(IVec2) -> i32) -> PhysicalWorld {
        let mut world = PhysicalWorld::default();
        for cy in -1..=0 {
            for cx in -2..=1 {
                let mut chunk = Chunk {
                    elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                };
                for y in 0..CHUNK_SIZE_USIZE {
                    for x in 0..CHUNK_SIZE_USIZE {
                        let tile =
                            IVec2::new(cx, cy) * CHUNK_SIZE as i32 + IVec2::new(x as i32, y as i32);
                        chunk.elevation[y][x] = height(tile);
                    }
                }
                world.insert_chunk(IVec2::new(cx, cy), chunk);
            }
        }
        world
    }

    fn smooth(world: &mut PhysicalWorld) {
        let mut smoothing = ElevationSmoothing::new(world);
        while !smoothing.advance_row(world) {}
    }

    fn assert_slopes(world: &PhysicalWorld) {
        for y in -8..8 {
            for x in -16..16 {
                let tile = IVec2::new(x, y);
                let elevation = world.get_elevation(tile).unwrap();
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if let Some(neighbor) = world.get_elevation(tile + IVec2::new(dx, dy)) {
                            assert!(elevation.abs_diff(neighbor) <= 1, "jump at {tile:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn steep_coasts_become_single_level_steps_across_chunk_boundaries() {
        let mut world = make_world(|tile| if tile.x < 0 { -128 } else { 256 });
        smooth(&mut world);
        assert_slopes(&world);
        for x in -16..16 {
            assert_eq!(world.get_elevation(IVec2::new(x, 0)), Some(x + 1));
        }
        let unchanged = world.iter_chunks().clone();
        smooth(&mut world);
        assert_eq!(
            world.iter_chunks(),
            &unchanged,
            "smoothing must be idempotent"
        );
    }

    #[test]
    fn isolated_height_changes_propagate_in_every_direction() {
        let center = IVec2::new(-8, 0);
        for (background, center_height) in [(256, 1), (-128, 0)] {
            let mut world = make_world(|tile| {
                if tile == center {
                    center_height
                } else {
                    background
                }
            });
            smooth(&mut world);
            assert_slopes(&world);
            for y in -8..8 {
                for x in -16..16 {
                    let tile = IVec2::new(x, y);
                    let distance = (tile - center).abs().max_element();
                    let expected = if background > 0 {
                        distance + 1
                    } else {
                        -distance
                    };
                    assert_eq!(world.get_elevation(tile), Some(expected), "at {tile:?}");
                }
            }
        }
    }

    #[test]
    fn irregular_terrain_keeps_its_coastline_and_is_independent_of_chunk_order() {
        for seed in [0_i32, 17, i32::MIN, i32::MAX] {
            let mut world = make_world(|tile| {
                (tile.x.wrapping_mul(1619) ^ tile.y.wrapping_mul(31337) ^ seed).rem_euclid(385)
                    - 128
            });
            let original = world.iter_chunks().clone();
            let mut reordered = PhysicalWorld::default();
            for (&position, &chunk) in &original {
                reordered.insert_chunk(position, chunk);
            }
            smooth(&mut world);
            smooth(&mut reordered);
            assert_eq!(world.iter_chunks(), reordered.iter_chunks());
            assert_slopes(&world);
            for (position, chunk) in world.iter_chunks() {
                for y in 0..CHUNK_SIZE_USIZE {
                    for x in 0..CHUNK_SIZE_USIZE {
                        let before = original[position].elevation[y][x];
                        let after = chunk.elevation[y][x];
                        assert_eq!(before > 0, after > 0);
                        assert!(if before > 0 {
                            after <= before
                        } else {
                            after >= before
                        });
                    }
                }
            }
        }
    }

    #[test]
    fn height_edits_clamp_against_diagonal_and_cross_chunk_neighbors() {
        let mut world = make_world(|_| 10);
        for tile in [IVec2::new(-1, -1), IVec2::ZERO, IVec2::new(7, 7)] {
            world.set_elevation(tile, i32::MAX);
            assert_eq!(world.get_elevation(tile), Some(11));
            assert_slopes(&world);
            world.set_elevation(tile, i32::MIN);
            assert_eq!(world.get_elevation(tile), Some(9));
            assert_slopes(&world);
            world.set_elevation(tile, 10);
        }
        world.set_elevation(-IVec2::ONE, 11);
        world.set_elevation(IVec2::ZERO, 0);
        assert_eq!(world.get_elevation(IVec2::ZERO), Some(10));
        assert_slopes(&world);
    }

    #[test]
    fn valid_ramps_and_empty_worlds_need_no_adjustment() {
        let mut world = make_world(|tile| tile.x);
        let original = world.iter_chunks().clone();
        smooth(&mut world);
        assert_eq!(world.iter_chunks(), &original);
        smooth(&mut PhysicalWorld::default());
    }
}
