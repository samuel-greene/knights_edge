use bevy::prelude::*;
use fastnoise_lite::{DomainWarpType, FastNoiseLite, FractalType, NoiseType};

use super::{MAX_ELEVATION, MIN_ELEVATION, WORLD_SIZE_TILES};
use crate::noise::white_noise_2d;

/// Main island groups; each region also contains smaller nearby islets.
pub const ISLAND_COUNT: usize = 5;
const ISLETS_PER_REGION: usize = 2;
const COAST_WARP_LIMIT: f32 = 64.0;
/// Fine coves and headlands fade out before reaching steep inland slopes.
const COAST_DETAIL_AMPLITUDE: f32 = 12.0;
const COAST_DETAIL_BAND: f32 = 64.0;
/// Preserve open ocean beyond the outer capes, including the warp displacement.
const OCEAN_BORDER: f32 = 32.0;
const LAND_EXTENT: f32 = 1.115;
/// Half of the narrowest strait, before the shared coastline warp is applied.
const STRAIT_HALF_WIDTH: f32 = 28.0;
/// Enlarge island footprints within the existing finite world bounds.
const ISLAND_SIZE_MULTIPLIER: f32 = 1.5;
/// Spread the rise toward highland peaks across hundreds of tiles so the
/// one-level limiter preserves the natural contours.
const COAST_RISE_DISTANCE: f32 = 340.0;
const INLAND_ELEVATION: f32 = 120.0;
const HILL_AMPLITUDE: f32 = 24.0;

#[derive(Debug, Clone)]
struct Ridge {
    start: Vec2,
    end: Vec2,
    start_width: f32,
    end_width: f32,
}

impl Ridge {
    fn land_distance(&self, position: Vec2) -> f32 {
        let axis = self.end - self.start;
        let along = ((position - self.start).dot(axis) / axis.length_squared()).clamp(0.0, 1.0);
        let width = self.start_width + (self.end_width - self.start_width) * along;
        width - position.distance(self.start + axis * along)
    }
}

#[derive(Debug, Clone)]
struct Islet {
    center: Vec2,
    radii: Vec2,
    gap: f32,
}

impl Islet {
    fn land_distance(&self, local: Vec2) -> f32 {
        (1.0 - ((local - self.center) / self.radii).length()) * self.radii.min_element()
    }
}

/// An island's climate is chosen once, independently of its location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandClimate {
    Temperate,
    Arid,
    Tundra,
}

#[derive(Debug, Clone)]
pub struct Island {
    pub center: Vec2,
    pub radii: Vec2,
    pub climate: IslandClimate,
    pub seed: i32,
    axis: Vec2,
    ridges: Vec<Ridge>,
    islets: Vec<Islet>,
}

impl Island {
    fn local_position(&self, position: Vec2) -> Vec2 {
        let offset = position - self.center;
        Vec2::new(offset.dot(self.axis), offset.dot(self.axis.perp())) / self.radii
    }

    fn mainland_distance(&self, local: Vec2) -> f32 {
        let core = 0.42 - local.length();
        self.ridges
            .iter()
            .fold(core, |inside, ridge| inside.max(ridge.land_distance(local)))
    }

    /// Keep the main ridge network and nearby islets as separate landmasses.
    /// The water gap around each islet creates a small inlet beside the main
    /// coast; the shared warp gives both shores the same natural distortion.
    fn land_distance(&self, warped_position: Vec2) -> f32 {
        let local = self.local_position(warped_position);
        let mut mainland = self.mainland_distance(local);
        let mut satellites = f32::NEG_INFINITY;
        for islet in &self.islets {
            let inside = islet.land_distance(local);
            mainland = mainland.min(-inside - islet.gap);
            satellites = satellites.max(inside);
        }
        mainland.max(satellites) * self.radii.min_element()
    }

    fn world_position(&self, local: Vec2) -> Vec2 {
        let offset = local * self.radii;
        self.center + self.axis * offset.x + self.axis.perp() * offset.y
    }

    pub fn land_extent(&self) -> f32 {
        self.radii.max_element() * LAND_EXTENT
            + (COAST_WARP_LIMIT + COAST_DETAIL_AMPLITUDE) * WORLD_SIZE_TILES as f32 / 2048.0
    }

    pub fn river_count(&self) -> usize {
        let variation = (self.seed as u32 % 2) as usize;
        let base = match self.climate {
            IslandClimate::Temperate => 15 + variation,
            IslandClimate::Arid => 6 + variation,
            IslandClimate::Tundra => 10 + variation,
        };
        base * 2
    }

    pub fn river_candidate(&self, index: usize) -> IVec2 {
        let random = |salt| white_noise_2d(self.seed.wrapping_add(salt), index as i32 + 193);
        let angle = std::f32::consts::TAU * index as f32 / self.river_count() as f32
            + random(71) * std::f32::consts::TAU / self.river_count() as f32;
        let radius = self.radii.min_element() * (0.055 + random(401) * 0.035);
        (self.center + Vec2::from_angle(angle) * radius)
            .round()
            .as_ivec2()
    }
}

#[derive(Resource)]
pub struct Archipelago {
    pub islands: Vec<Island>,
    coastline_warp: FastNoiseLite,
    inlet_warp: FastNoiseLite,
    coast_detail: FastNoiseLite,
    scale: f32,
}

impl Archipelago {
    pub fn new(seed: i32) -> Self {
        let random =
            |index: usize, salt: i32| white_noise_2d(seed.wrapping_add(salt), index as i32 + 719);
        let mut climates = [
            IslandClimate::Temperate,
            IslandClimate::Arid,
            IslandClimate::Tundra,
        ];
        // Shuffle a guaranteed sample of all three climates, then choose the
        // remaining climates freely. There is no latitude/temperature field.
        for index in (1..climates.len()).rev() {
            let other = (random(index, 113) * (index + 1) as f32) as usize;
            climates.swap(index, other.min(index));
        }
        let scale = WORLD_SIZE_TILES as f32 / 2048.0;
        let islands = (0..ISLAND_COUNT)
            .map(|index| {
                let center = if index == 0 {
                    Vec2::ZERO
                } else {
                    let angle = std::f32::consts::FRAC_PI_4
                        + (index - 1) as f32 * std::f32::consts::FRAC_PI_2
                        + (random(index, 37) - 0.5) * 0.16;
                    Vec2::from_angle(angle) * (550.0 + random(index, 53) * 30.0) * scale
                };
                let radius = (600.0 + random(index, 97) * 50.0) * scale * ISLAND_SIZE_MULTIPLIER;
                let variation = |salt| random(index, salt);
                let spine = [
                    Vec2::new(-0.72, (variation(181) - 0.5) * 0.55),
                    Vec2::new(-0.26, (variation(191) - 0.5) * 0.60),
                    Vec2::new(0.25, (variation(197) - 0.5) * 0.60),
                    Vec2::new(0.74, (variation(211) - 0.5) * 0.55),
                ];
                let widths = [
                    0.12 + variation(223) * 0.10,
                    0.25 + variation(227) * 0.10,
                    0.23 + variation(229) * 0.12,
                    0.12 + variation(233) * 0.10,
                ];
                // A bent, tapered spine can form a crescent or an elongated
                // mainland. Zero, one or two offset headlands give each island
                // a different silhouette instead of repeating a star shape.
                let mut ridges: Vec<_> = (0..3)
                    .map(|part| Ridge {
                        start: spine[part],
                        end: spine[part + 1],
                        start_width: widths[part],
                        end_width: widths[part + 1],
                    })
                    .collect();
                let branches = ((variation(239) * 3.0) as usize).min(2);
                for branch in 0..branches {
                    let salt = branch as i32 * 31;
                    let root = if variation(241 + salt) > 0.5 { 1 } else { 2 };
                    let side = if branch == 0 { 1.0 } else { -1.0 };
                    ridges.push(Ridge {
                        start: spine[root],
                        end: Vec2::new(
                            (variation(251 + salt) - 0.5) * 0.85,
                            side * (0.55 + variation(257 + salt) * 0.24),
                        ),
                        start_width: widths[root] * 0.90,
                        end_width: 0.11 + variation(263 + salt) * 0.07,
                    });
                }
                Island {
                    center,
                    radii: Vec2::new(radius, radius * (0.90 + random(index, 101) * 0.10)),
                    climate: if index < climates.len() {
                        climates[index]
                    } else {
                        climates[((random(index, 127) * 3.0) as usize).min(2)]
                    },
                    seed: seed.wrapping_add(index as i32 * 1619),
                    axis: Vec2::from_angle(random(index, 151) * std::f32::consts::TAU),
                    ridges,
                    islets: Vec::new(),
                }
            })
            .collect();
        let mut coastline_warp = FastNoiseLite::with_seed(seed.wrapping_add(173));
        coastline_warp.set_noise_type(Some(NoiseType::OpenSimplex2));
        // Bend the region boundaries at island and inlet scales; finer coves
        // use a separate coast-only layer so inland slopes remain gentle.
        coastline_warp.set_frequency(Some(0.0075 / scale));
        coastline_warp.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
        coastline_warp.set_domain_warp_amp(Some(96.0 * scale));
        let mut inlet_warp = FastNoiseLite::with_seed(seed.wrapping_add(277));
        inlet_warp.set_frequency(Some(0.018 / scale));
        inlet_warp.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
        inlet_warp.set_domain_warp_amp(Some(20.0 * scale));
        let mut coast_detail = FastNoiseLite::with_seed(seed.wrapping_add(523));
        coast_detail.set_noise_type(Some(NoiseType::OpenSimplex2));
        coast_detail.set_frequency(Some(0.045 / scale));
        coast_detail.set_fractal_type(Some(FractalType::FBm));
        coast_detail.set_fractal_octaves(Some(3));
        coast_detail.set_fractal_lacunarity(Some(2.0));
        coast_detail.set_fractal_gain(Some(0.45));
        let mut map = Self {
            islands,
            coastline_warp,
            inlet_warp,
            coast_detail,
            scale,
        };
        map.add_nearby_islets();
        map
    }

    fn add_nearby_islets(&mut self) {
        for index in 0..self.islands.len() {
            let island = &self.islands[index];
            let random =
                |salt, islet| white_noise_2d(island.seed.wrapping_add(salt), islet as i32 + 983);
            let phase = random(293, 0) * std::f32::consts::TAU;
            let mut islets = Vec::new();
            for islet_index in 0..ISLETS_PER_REGION {
                let angle = phase
                    + islet_index as f32 * std::f32::consts::PI
                    + (random(307, islet_index) - 0.5) * 0.4;
                let direction = Vec2::from_angle(angle);
                let radius = 0.075 + random(311, islet_index) * 0.025;
                // Probe the first coast of this region, including straits and
                // the map edge. Place the islet just inside it so even crowded
                // regions have room for a nearby satellite instead of a distant dot.
                let shore = (1..=160)
                    .map(|step| step as f32 * 0.01)
                    .find(|&distance| {
                        let local = direction * distance;
                        let position = island.world_position(local);
                        (island.mainland_distance(local) * island.radii.min_element())
                            .min(self.region_limit(island, position))
                            <= 0.0
                    })
                    .expect("finite island coastline");
                islets.push(Islet {
                    center: direction * (shore - radius * 0.3),
                    radii: Vec2::new(radius, radius * (0.85 + random(313, islet_index) * 0.3)),
                    gap: 0.028 + random(317, islet_index) * 0.012,
                });
            }
            self.islands[index].islets = islets;
        }
    }

    fn warped_position(&self, position: Vec2) -> Vec2 {
        let (x, y) = self.coastline_warp.domain_warp_2d(position.x, position.y);
        let (inlet_x, inlet_y) = self.inlet_warp.domain_warp_2d(x, y);
        position
            + (Vec2::new(inlet_x, inlet_y) - position)
                .clamp_length_max(COAST_WARP_LIMIT * self.scale)
    }

    fn nearest_island(&self, warped_position: Vec2) -> &Island {
        self.islands
            .iter()
            .min_by(|a, b| {
                a.center
                    .distance_squared(warped_position)
                    .total_cmp(&b.center.distance_squared(warped_position))
            })
            .expect("archipelago always contains five islands")
    }

    /// Clip only overlapping headlands at the drainage-region boundaries.
    /// A narrow strait keeps the enlarged islands separate; the shared warp
    /// bends these boundaries into the same irregular coastline as the ridges.
    fn region_limit(&self, island: &Island, warped_position: Vec2) -> f32 {
        let outer_coast = WORLD_SIZE_TILES as f32 / 2.0
            - (COAST_WARP_LIMIT + COAST_DETAIL_AMPLITUDE + OCEAN_BORDER) * self.scale;
        let mut inside = outer_coast - warped_position.abs().max_element();
        for other in &self.islands {
            let separation = other.center - island.center;
            let distance = separation.length();
            if distance < 0.001 {
                continue;
            }
            let normal = separation / distance;
            let midpoint = (island.center + other.center) * 0.5;
            let to_boundary = (midpoint - warped_position).dot(normal);
            inside = inside.min(to_boundary - STRAIT_HALF_WIDTH * self.scale);
        }
        inside
    }

    fn bounded_land_distance(&self, island: &Island, warped_position: Vec2) -> f32 {
        let inside = island
            .land_distance(warped_position)
            .min(self.region_limit(island, warped_position));
        let coast_weight = (1.0 - inside.abs() / (COAST_DETAIL_BAND * self.scale)).clamp(0.0, 1.0);
        if coast_weight == 0.0 {
            return inside;
        }
        let fade = coast_weight * coast_weight * (3.0 - 2.0 * coast_weight);
        let detail = self
            .coast_detail
            .get_noise_2d(warped_position.x, warped_position.y);
        inside + detail * COAST_DETAIL_AMPLITUDE * self.scale * fade
    }

    #[cfg(test)]
    pub fn land_distance(&self, island: &Island, position: Vec2) -> f32 {
        self.bounded_land_distance(island, self.warped_position(position))
    }

    fn land_elevation(&self, inside: f32, detail: f32) -> i32 {
        let inland = (inside / (COAST_RISE_DISTANCE * self.scale)).clamp(0.0, 1.0);
        let inland = inland * inland * (3.0 - 2.0 * inland);
        // Keep shallow land at level 1 so rounding preserves the coastline.
        (inland * (INLAND_ELEVATION + detail * HILL_AMPLITUDE))
            .round()
            .clamp(1.0, MAX_ELEVATION as f32) as i32
    }

    /// The islands are the exposed ridges of one continuous continental shelf.
    /// The same warped coordinates shape the shelf and all five uplifts, so the
    /// sea floor does not fall into five separate circular bowls. Final heights
    /// are rounded to whole terrain levels, with land kept above sea level.
    pub fn sample(&self, tile: IVec2, detail: f32) -> (&Island, i32) {
        let position = tile.as_vec2() + Vec2::splat(0.5);
        let warped = self.warped_position(position);
        let island = self.nearest_island(warped);
        let inside = self.bounded_land_distance(island, warped);
        let smoothstep = |value: f32| {
            let value = value.clamp(0.0, 1.0);
            value * value * (3.0 - 2.0 * value)
        };
        let elevation = if inside > 0.0 {
            self.land_elevation(inside, detail)
        } else {
            let continental_radius = (warped / (900.0 * self.scale)).length();
            let shelf = -1.0
                + (MIN_ELEVATION as f32 + 1.0) * smoothstep((continental_radius - 0.55) / 0.55);
            let coast = MIN_ELEVATION as f32 * smoothstep(-inside / (150.0 * self.scale));
            shelf.max(coast).round() as i32
        };
        (island, elevation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coastlines_have_fine_detail_along_drainage_boundaries() {
        for seed in [crate::noise::WORLD_SEED, 17] {
            let map = Archipelago::new(seed);
            let island = &map.islands[0];
            let other = &map.islands[1];
            let normal = (other.center - island.center).normalize();
            let edge =
                (island.center + other.center) * 0.5 - normal * STRAIT_HALF_WIDTH * map.scale;
            let mut raw = Vec::new();
            let mut detailed = Vec::new();
            for along in (-128..=128).step_by(2) {
                let point = edge + normal.perp() * along as f32;
                raw.push(
                    island
                        .land_distance(point)
                        .min(map.region_limit(island, point)),
                );
                detailed.push(map.bounded_land_distance(island, point));
            }
            let roughness = |samples: &[f32]| {
                samples
                    .windows(3)
                    .map(|w| (w[0] - 2.0 * w[1] + w[2]).abs())
                    .sum::<f32>()
                    / (samples.len() - 2) as f32
            };
            let base = roughness(&raw);
            let fine = roughness(&detailed);
            eprintln!("seed {seed}: coastline detail {base:.3} -> {fine:.3}");
            assert!(
                fine > base * 2.0 + 0.05,
                "the coastline still follows a smooth region boundary"
            );
        }
    }

    #[test]
    fn rivers_double_the_previous_counts_and_start_near_island_centers() {
        for seed in [crate::noise::WORLD_SEED, 17] {
            let map = Archipelago::new(seed);
            for island in &map.islands {
                let variation = island.seed as u32 as usize % 2;
                let previous = match island.climate {
                    IslandClimate::Temperate => 3 + variation,
                    IslandClimate::Arid => 1 + variation,
                    IslandClimate::Tundra => 2 + variation,
                };
                assert_eq!(island.river_count(), previous * 2);
                for index in 0..island.river_count() {
                    let fraction = island
                        .river_candidate(index)
                        .as_vec2()
                        .distance(island.center)
                        / island.radii.min_element();
                    assert!(
                        (0.05..0.095).contains(&fraction),
                        "source should be in the central 10%: {fraction}"
                    );
                }
            }
        }
    }

    #[test]
    fn terrain_rounds_to_nearest_level_within_height_limits() {
        let map = Archipelago::new(crate::noise::WORLD_SEED);
        // Test the full inland profile without coastline attenuation.
        for (detail, expected) in [
            (-1_000.0, 1),
            (-1.0, 96),
            (-0.1, 118),
            (-0.01, 120),
            (0.01, 120),
            (0.1, 122),
            (1.0, MAX_ELEVATION),
            (1_000.0, MAX_ELEVATION),
        ] {
            assert_eq!(
                map.land_elevation(COAST_RISE_DISTANCE * map.scale, detail),
                expected
            );
        }
        let ocean_corner = IVec2::splat(WORLD_SIZE_TILES / 2 - 1);
        assert_eq!(map.sample(ocean_corner, 0.0).1, MIN_ELEVATION);
    }

    #[test]
    fn integer_levels_preserve_land_and_ocean_at_the_coastline() {
        for seed in [crate::noise::WORLD_SEED, 0, i32::MIN, i32::MAX] {
            let map = Archipelago::new(seed);
            let mut shallow_land = 0;
            let edge = WORLD_SIZE_TILES / 2;
            for y in (-edge..edge).step_by(16) {
                for x in (-edge..edge).step_by(16) {
                    let tile = IVec2::new(x, y);
                    let (island, elevation) = map.sample(tile, 0.0);
                    let inside = map.land_distance(island, tile.as_vec2() + Vec2::splat(0.5));
                    assert!((MIN_ELEVATION..=MAX_ELEVATION).contains(&elevation));
                    assert_eq!(elevation > 0, inside > 0.0, "seed {seed}, {tile:?}");
                    if inside > 0.0 && inside < 1.0 {
                        assert_eq!(elevation, 1, "shallow land must remain above sea level");
                        shallow_land += 1;
                    }
                }
            }
            assert!(shallow_land > 0, "the test must cover shallow coastal land");
        }
    }

    #[test]
    fn ridge_networks_have_deep_bays_above_a_shared_shelf() {
        for seed in [0, 17, 1000, 2000, i32::MIN, i32::MAX] {
            let map = Archipelago::new(seed);
            for island in &map.islands {
                let mut shortest = f32::INFINITY;
                let mut longest = 0.0_f32;
                for direction in 0..32 {
                    let axis = Vec2::from_angle(direction as f32 * std::f32::consts::TAU / 32.0);
                    let steps = (island.land_extent() / 4.0).ceil() as i32 + 1;
                    let shore = (1..=steps)
                        .map(|step| step as f32 * 4.0)
                        .find(|&distance| {
                            // Test the ridge silhouette before neighboring landmasses
                            // and the map edge trim its longest headlands.
                            island
                                .land_distance(map.warped_position(island.center + axis * distance))
                                <= 0.0
                        })
                        .expect("bounded coastline");
                    shortest = shortest.min(shore);
                    longest = longest.max(shore);
                }
                assert!(
                    longest / shortest > 1.75,
                    "seed {seed} has an overly round island: {shortest}..{longest}"
                );
                // All exposed peaks rise from the same shallow continental
                // platform, including the channels between the main islands.
                for step in 0..=64 {
                    let tile = (island.center * step as f32 / 64.0).as_ivec2();
                    assert!(
                        map.sample(tile, 0.0).1 > -6,
                        "continental shelf disconnected"
                    );
                }
            }
        }
    }

    #[test]
    fn layouts_keep_five_separate_islands_inside_an_ocean_border() {
        for seed in 0..64 {
            let map = Archipelago::new(seed);
            assert_eq!(map.islands.len(), ISLAND_COUNT);
            for climate in [
                IslandClimate::Temperate,
                IslandClimate::Arid,
                IslandClimate::Tundra,
            ] {
                assert!(map.islands.iter().any(|island| island.climate == climate));
            }
            // Oversized headlands may reach the edge of their region;
            // the warped outer coast must still leave an ocean border.
            let edge = WORLD_SIZE_TILES / 2 - 1;
            for coordinate in (-edge..=edge).step_by(16) {
                for tile in [
                    IVec2::new(coordinate, edge),
                    IVec2::new(coordinate, -edge),
                    IVec2::new(edge, coordinate),
                    IVec2::new(-edge, coordinate),
                ] {
                    assert!(
                        map.sample(tile, 0.0).1 <= 0,
                        "land reached the world border"
                    );
                }
            }
            for (index, island) in map.islands.iter().enumerate() {
                for other in &map.islands[index + 1..] {
                    let water_samples = (0..=128)
                        .filter(|&step| {
                            let tile = island
                                .center
                                .lerp(other.center, step as f32 / 128.0)
                                .as_ivec2();
                            map.sample(tile, 0.0).1 <= 0
                        })
                        .count();
                    assert!(
                        water_samples >= 3,
                        "enlarged islands need a navigable channel"
                    );
                }
            }
            assert!(map.sample(IVec2::ZERO, -1.0).1 > 0);
        }
        let first = Archipelago::new(1000);
        let second = Archipelago::new(2000);
        assert!(
            first
                .islands
                .iter()
                .zip(second.islands.iter())
                .any(|(a, b)| a.climate != b.climate)
        );
    }
}
