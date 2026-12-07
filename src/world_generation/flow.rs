use bevy::prelude::*;

use super::{CHUNK_SIZE, CHUNK_SIZE_USIZE, PhysicalWorld, TileType};

/// Each grid corner has one owner, including corners on chunk boundaries.
/// A water tile's 2x2 matrix references these shared vectors rather than storing
/// four independent copies that could disagree along a common edge.
pub(super) type CornerFlowChunk = [[Vec2; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];

const AMBIENT_FLOW: Vec2 = Vec2::new(0.2, 0.0);
const CORNER_TILES: [IVec2; 4] = [
    IVec2::new(-1, -1),
    IVec2::new(0, -1),
    IVec2::new(-1, 0),
    IVec2::ZERO,
];

/// Pairs of touching tiles at a grid corner, with the normal from A to B.
const CORNER_FACES: [(usize, usize, Vec2); 4] = [
    (0, 1, Vec2::X),
    (2, 3, Vec2::X),
    (0, 2, Vec2::Y),
    (1, 3, Vec2::Y),
];

/// Project incoming flow onto each bank's tangent. Leaving/grazing flow is
/// unchanged. Do not normalize afterward: projection removes speed, and a
/// head-on impact (or blocked corner) can legitimately stop the water.
fn project_shoreline_flow(mut velocity: Vec2, tiles: [Option<TileType>; 4]) -> Vec2 {
    for (a, b, normal) in CORNER_FACES {
        let outward = match (tiles[a], tiles[b]) {
            (Some(TileType::Water), Some(other)) if other != TileType::Water => -normal,
            (Some(other), Some(TileType::Water)) if other != TileType::Water => normal,
            _ => continue,
        };
        let incoming = velocity.dot(outward);
        if incoming < 0.0 {
            velocity -= outward * incoming;
        }
    }
    velocity
}

impl PhysicalWorld {
    pub fn water_flow_revision(&self) -> u64 {
        self.flow_revision
    }

    pub(crate) fn invalidate_water_flow(&mut self, chunk: IVec2) {
        for y in -1..=1 {
            for x in -1..=1 {
                self.corner_flows.remove(&(chunk + IVec2::new(x, y)));
            }
        }
        self.flow_revision = self.flow_revision.wrapping_add(1);
    }

    /// Keep an existing downstream channel's direction when a tributary joins.
    pub(crate) fn seed_river_flow(&mut self, tile: IVec2, direction: Vec2) {
        if self.get_tile(tile) == Some(TileType::Water) && direction.is_finite() {
            self.river_flow
                .entry(tile)
                .or_insert(direction.normalize_or_zero());
            self.invalidate_water_flow(tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)));
        }
    }

    /// Routed water has a current assigned during river and lake generation.
    pub(crate) fn has_routed_water_flow(&self, tile: IVec2) -> bool {
        self.river_flow
            .get(&tile)
            .is_some_and(|flow| *flow != Vec2::ZERO)
    }

    /// Bottom-left, bottom-right / top-left, top-right, matching the shader.
    pub fn get_water_flow(&self, tile: IVec2) -> Option<[[Vec2; 2]; 2]> {
        (self.get_tile(tile) == Some(TileType::Water)).then(|| {
            [
                [
                    self.water_flow_corner(tile),
                    self.water_flow_corner(tile + IVec2::X),
                ],
                [
                    self.water_flow_corner(tile + IVec2::Y),
                    self.water_flow_corner(tile + IVec2::ONE),
                ],
            ]
        })
    }

    pub fn water_flow_corner(&self, node: IVec2) -> Vec2 {
        self.generated_corner_flow(node).unwrap_or_else(|| {
            self.corner_flow_from_terrain(node, Vec2::ZERO)
                .unwrap_or(Vec2::ZERO)
        })
    }

    fn generated_corner_flow(&self, node: IVec2) -> Option<Vec2> {
        let chunk = node.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = node.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.corner_flows
            .get(&chunk)
            .map(|flows| flows[local.y as usize][local.x as usize])
    }

    fn corner_flow_from_terrain(&self, node: IVec2, previous: Vec2) -> Option<Vec2> {
        let mut wet = false;
        let mut channel = Vec2::ZERO;
        let mut heights = [0.0; 4];
        let mut tiles = [None; 4];
        let fallback = self
            .get_elevation(node)
            .or_else(|| {
                CORNER_TILES
                    .into_iter()
                    .find_map(|offset| self.get_elevation(node + offset))
            })
            .unwrap_or(0) as f32;
        for (index, offset) in CORNER_TILES.into_iter().enumerate() {
            let tile = node + offset;
            heights[index] = self
                .get_elevation(tile)
                .map_or(fallback, |height| height as f32);
            tiles[index] = self.get_tile(tile);
            if tiles[index] == Some(TileType::Water) {
                wet = true;
                channel += self.river_flow.get(&tile).copied().unwrap_or(Vec2::ZERO);
            }
        }
        if !wet {
            return None;
        }
        let downhill = Vec2::new(
            heights[0] + heights[2] - heights[1] - heights[3],
            heights[0] + heights[1] - heights[2] - heights[3],
        )
        .normalize_or_zero();
        let velocity = if let Some(direction) = channel.try_normalize() {
            // River routing wins over local uphill or sideways bed samples.
            let grade = if downhill.dot(direction) > 0.0 {
                downhill * 0.2
            } else {
                Vec2::ZERO
            };
            (direction + grade + previous * 0.1).normalize_or_zero()
        } else if downhill != Vec2::ZERO {
            (downhill + previous * 0.2).normalize_or_zero() * 0.6
        } else if previous.length_squared() > 0.0001 {
            // Flat ocean and terraces inherit nearby currents.
            previous
        } else {
            AMBIENT_FLOW
        };
        Some(project_shoreline_flow(velocity, tiles))
    }

    /// Called in stable chunk scan order after all rivers and banks are final.
    /// Previously generated west/south corners gently align neighboring flow.
    pub(super) fn generate_water_flow_chunk(&mut self, chunk: IVec2) {
        let mut flows = [[Vec2::ZERO; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        let origin = chunk * CHUNK_SIZE as i32;
        let mut wet = false;
        for y in 0..CHUNK_SIZE_USIZE {
            for x in 0..CHUNK_SIZE_USIZE {
                let node = origin + IVec2::new(x as i32, y as i32);
                let west = if x > 0 {
                    flows[y][x - 1]
                } else {
                    self.generated_corner_flow(node - IVec2::X)
                        .unwrap_or(Vec2::ZERO)
                };
                let south = if y > 0 {
                    flows[y - 1][x]
                } else {
                    self.generated_corner_flow(node - IVec2::Y)
                        .unwrap_or(Vec2::ZERO)
                };
                let count = usize::from(west != Vec2::ZERO) + usize::from(south != Vec2::ZERO);
                let previous = (west + south) / count.max(1) as f32;
                let flow = self.corner_flow_from_terrain(node, previous);
                wet |= flow.is_some(); // Cache valid stagnant water as well as moving water.
                flows[y][x] = flow.unwrap_or(Vec2::ZERO);
            }
        }
        if wet {
            self.corner_flows.insert(chunk, flows);
        }
        self.flow_revision = self.flow_revision.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, Chunk};

    fn water_world(height: impl Fn(IVec2) -> i32) -> PhysicalWorld {
        let mut world = PhysicalWorld::default();
        for cy in -1..=0 {
            for cx in -1..=0 {
                let mut chunk = Chunk {
                    elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                };
                for y in 0..CHUNK_SIZE_USIZE {
                    for x in 0..CHUNK_SIZE_USIZE {
                        chunk.elevation[y][x] = height(
                            IVec2::new(cx, cy) * CHUNK_SIZE as i32 + IVec2::new(x as i32, y as i32),
                        );
                    }
                }
                world.insert_chunk(IVec2::new(cx, cy), chunk);
            }
        }
        world
    }

    fn generate(world: &mut PhysicalWorld) {
        for y in -1..=0 {
            for x in -1..=0 {
                world.generate_water_flow_chunk(IVec2::new(x, y));
            }
        }
    }

    #[test]
    fn matrices_share_exact_edges_across_negative_chunk_boundaries() {
        let mut world = water_world(|tile| -tile.x);
        generate(&mut world);
        for tile in [IVec2::new(-1, -1), IVec2::new(-1, 0), IVec2::ZERO] {
            let flow = world.get_water_flow(tile).unwrap();
            let right = world.get_water_flow(tile + IVec2::X).unwrap();
            let top = world.get_water_flow(tile + IVec2::Y).unwrap();
            assert_eq!(flow[0][1], right[0][0]);
            assert_eq!(flow[1][1], right[1][0]);
            assert_eq!(flow[1], top[0]);
            for velocity in flow.into_iter().flatten() {
                assert!(velocity.is_finite() && velocity.x > 0.0);
            }
        }
    }

    #[test]
    fn rivers_follow_the_channel_over_an_opposing_terrain_gradient() {
        let mut world = water_world(|tile| tile.x);
        for y in -7..=7 {
            world.seed_river_flow(IVec2::new(0, y), Vec2::Y);
        }
        generate(&mut world);
        for velocity in world
            .get_water_flow(IVec2::ZERO)
            .unwrap()
            .into_iter()
            .flatten()
        {
            assert!(
                velocity.normalize().dot(Vec2::Y) > 0.95,
                "channel flow was reversed: {velocity:?}"
            );
        }
    }

    #[test]
    fn flat_water_inherits_neighbors_and_junctions_keep_downstream_flow() {
        let mut world = water_world(|_| 0);
        world.seed_river_flow(-IVec2::ONE, Vec2::Y);
        world.seed_river_flow(-IVec2::ONE, Vec2::X);
        generate(&mut world);
        assert_eq!(world.river_flow[&-IVec2::ONE], Vec2::Y);
        let downstream = world.water_flow_corner(IVec2::ZERO);
        let flat_neighbor = world.water_flow_corner(IVec2::X);
        assert!(downstream.y > 0.9 && flat_neighbor.y > 0.0);
        let before = world.get_water_flow(IVec2::ZERO).unwrap();
        generate(&mut world);
        assert_eq!(world.get_water_flow(IVec2::ZERO).unwrap(), before);
        let revision = world.water_flow_revision();
        world.set_tile(IVec2::ZERO, TileType::Stone);
        assert!(world.get_water_flow(IVec2::ZERO).is_none());
        assert!(world.water_flow_revision() > revision);
        assert!(world.water_flow_corner(IVec2::ONE).is_finite());
    }

    #[test]
    fn inward_flow_projects_onto_banks_without_restoring_lost_speed() {
        let w = Some(TileType::Water);
        let land = Some(TileType::Stone);
        // All four bank orientations; projection preserves the signed tangent.
        for (tiles, incoming, expected) in [
            (
                [w, land, w, land],
                Vec2::new(2.0, -3.0),
                Vec2::new(0.0, -3.0),
            ),
            (
                [land, w, land, w],
                Vec2::new(-2.0, 3.0),
                Vec2::new(0.0, 3.0),
            ),
            (
                [w, w, land, land],
                Vec2::new(-3.0, 2.0),
                Vec2::new(-3.0, 0.0),
            ),
            (
                [land, land, w, w],
                Vec2::new(3.0, -2.0),
                Vec2::new(3.0, 0.0),
            ),
        ] {
            let projected = project_shoreline_flow(incoming, tiles);
            assert_eq!(projected, expected);
            assert!(projected.length() < incoming.length());
            assert_eq!(
                project_shoreline_flow(-incoming, tiles),
                -incoming,
                "flow already leaving the bank must be unchanged"
            );
            assert_eq!(project_shoreline_flow(expected, tiles), expected);
        }
    }

    #[test]
    fn head_on_and_closed_corner_impacts_can_stagnate() {
        let w = Some(TileType::Water);
        let land = Some(TileType::Sand);
        assert_eq!(
            project_shoreline_flow(Vec2::X, [w, land, w, land]),
            Vec2::ZERO
        );
        assert_eq!(
            project_shoreline_flow(-Vec2::ONE, [land, land, land, w]),
            Vec2::ZERO
        );
        assert_eq!(
            project_shoreline_flow(Vec2::new(-2.0, 3.0), [land, land, land, w]),
            Vec2::new(0.0, 3.0)
        );
        assert_eq!(
            project_shoreline_flow(Vec2::new(2.0, 3.0), [land, land, land, w]),
            Vec2::new(2.0, 3.0)
        );
        // Diagonally disconnected water does not flow through the solid corners.
        assert_eq!(
            project_shoreline_flow(Vec2::ONE, [w, land, land, w]),
            Vec2::ZERO
        );
    }

    #[test]
    fn generated_bank_flows_stay_tangent_and_shared_across_chunks() {
        let mut world = water_world(|_| 0);
        for y in -8..8 {
            for x in 0..8 {
                world.set_tile(IVec2::new(x, y), TileType::Stone);
            }
            world.seed_river_flow(IVec2::new(-1, y), Vec2::ONE);
        }
        generate(&mut world);
        let below = world.get_water_flow(IVec2::new(-1, -1)).unwrap();
        let above = world.get_water_flow(IVec2::new(-1, 0)).unwrap();
        assert_eq!(below[1], above[0]);
        for velocity in [below[0][1], below[1][1], above[1][1]] {
            assert_eq!(velocity.x, 0.0, "flow must not enter the eastern bank");
            assert!(velocity.y > 0.0 && velocity.length() < 1.0);
        }
    }
}
