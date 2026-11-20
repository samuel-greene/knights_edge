use bevy::prelude::*;
use fastnoise_lite::*;

use crate::world_generation::{CHUNK_SIZE, CHUNK_SIZE_USIZE};

/// Fixed world seed
pub const WORLD_SEED: i32 = 846_219;

pub struct NoisePlugin;

impl Plugin for NoisePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, init_noise_resources);
    }
}

// WorldNoise resource
#[derive(Resource)]
pub struct WorldNoiseFunctions {
    seed: i32,
    elevation_noise: FastNoiseLite,
    dirt_patch_noise: FastNoiseLite,
    dense_grass_patch_noise: FastNoiseLite,
    moisture_noise: FastNoiseLite,
}
impl WorldNoiseFunctions {
    /// Normalized floating-point detail for broad terrain hills (-1..1).
    /// Terrain shaping applies its amplitude before rounding the final height.
    pub fn gen_chunk_height_detail(
        &self,
        chunk_coord: IVec2,
    ) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        // Sample noise pixels
        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                let offset_x = (self.seed.wrapping_mul(1619) % 100000) as f32;
                let offset_y = (self.seed.wrapping_mul(31337) % 100000) as f32;

                let global_x = chunk_coord.x as f32 * CHUNK_SIZE as f32 + x as f32 + offset_x;
                let global_y = chunk_coord.y as f32 * CHUNK_SIZE as f32 + y as f32 + offset_y;
                // Domain warp
                let (dx, dy) = self.elevation_noise.domain_warp_2d(global_x, global_y);

                noise_data[y][x] = self.elevation_noise.get_noise_2d(dx, dy);
            }
        }
        noise_data
    }
    pub fn gen_chunk_moisture(
        &self,
        chunk_coord: IVec2,
    ) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        // Sample noise pixels
        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                // Domain warp
                let global_x = chunk_coord.x as f32 * CHUNK_SIZE as f32 + x as f32;
                let global_y = chunk_coord.y as f32 * CHUNK_SIZE as f32 + y as f32;
                let (dx, dy) = self.moisture_noise.domain_warp_2d(global_x, global_y);

                let negative_1_to_1 = self.moisture_noise.get_noise_2d(dx, dy);
                // Remap the -1..1 range data to the 0..1 range:
                noise_data[y][x] = (negative_1_to_1 + 1.) / 2.;
            }
        }
        noise_data
    }
    pub fn gen_chunk_dirt_patches(
        &self,
        chunk_coord: IVec2,
    ) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        // Sample noise pixels
        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                // Domain warp
                let global_x = chunk_coord.x as f32 * CHUNK_SIZE as f32 + x as f32;
                let global_y = chunk_coord.y as f32 * CHUNK_SIZE as f32 + y as f32;
                let (dx, dy) = self.dirt_patch_noise.domain_warp_2d(global_x, global_y);

                let negative_1_to_1 = self.dirt_patch_noise.get_noise_2d(dx, dy);
                // Remap the -1..1 range data to the 0..1 range:
                noise_data[y][x] = (negative_1_to_1 + 1.) / 2.;
            }
        }
        noise_data
    }
    pub fn gen_chunk_dense_grass_patches(
        &self,
        chunk_coord: IVec2,
    ) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                let global_x = chunk_coord.x as f32 * CHUNK_SIZE as f32 + x as f32;
                let global_y = chunk_coord.y as f32 * CHUNK_SIZE as f32 + y as f32;
                noise_data[y][x] = (self
                    .dense_grass_patch_noise
                    .get_noise_2d(global_x, global_y)
                    + 1.0)
                    / 2.0;
            }
        }
        noise_data
    }
}

impl WorldNoiseFunctions {
    pub fn seed(&self) -> i32 {
        self.seed
    }

    pub fn new(seed: i32) -> Self {
        let mut elevation_noise = FastNoiseLite::with_seed(seed);
        elevation_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
        // Finer hill contours with diminishing octave amplitudes retain gentle
        // slopes; shoreline detail is shaped separately by the archipelago.
        elevation_noise.set_frequency(Some(0.0016));

        elevation_noise.set_fractal_type(Some(FractalType::FBm));
        elevation_noise.set_fractal_octaves(Some(4));
        elevation_noise.set_fractal_lacunarity(Some(2.0));
        elevation_noise.set_fractal_gain(Some(0.35));
        elevation_noise.set_fractal_weighted_strength(Some(0.0));

        elevation_noise.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
        elevation_noise.set_domain_warp_amp(Some(40.0));

        let mut moisture_noise = FastNoiseLite::with_seed(seed.wrapping_add(2));
        moisture_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
        moisture_noise.set_frequency(Some(0.005));

        moisture_noise.set_fractal_type(Some(FractalType::FBm));
        moisture_noise.set_fractal_octaves(Some(5));
        moisture_noise.set_fractal_lacunarity(Some(2.0));
        moisture_noise.set_fractal_gain(Some(0.5));
        moisture_noise.set_fractal_weighted_strength(Some(0.0));

        moisture_noise.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
        moisture_noise.set_domain_warp_amp(Some(20.0));

        let mut dirt_patch_noise = FastNoiseLite::with_seed(seed);
        dirt_patch_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
        dirt_patch_noise.set_frequency(Some(0.08));

        dirt_patch_noise.set_fractal_type(Some(FractalType::FBm));
        dirt_patch_noise.set_fractal_octaves(Some(5));
        dirt_patch_noise.set_fractal_lacunarity(Some(2.0));
        dirt_patch_noise.set_fractal_gain(Some(0.5));
        dirt_patch_noise.set_fractal_weighted_strength(Some(0.0));

        dirt_patch_noise.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
        dirt_patch_noise.set_domain_warp_amp(Some(1.0));

        // Lower-frequency noise creates broad, contiguous clusters rather than a
        // uniform scatter of dense grass.
        let mut dense_grass_patch_noise = FastNoiseLite::with_seed(seed.wrapping_add(37));
        dense_grass_patch_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
        dense_grass_patch_noise.set_frequency(Some(0.055));
        dense_grass_patch_noise.set_fractal_type(Some(FractalType::FBm));
        dense_grass_patch_noise.set_fractal_octaves(Some(2));
        dense_grass_patch_noise.set_fractal_lacunarity(Some(2.0));
        dense_grass_patch_noise.set_fractal_gain(Some(0.5));

        Self {
            seed,
            elevation_noise,
            dirt_patch_noise,
            dense_grass_patch_noise,
            moisture_noise,
        }
    }
}

pub fn init_noise_resources(mut commands: Commands) {
    let seed = WORLD_SEED;
    info!("Generating world with seed {seed}");
    commands.insert_resource(WorldNoiseFunctions::new(seed));
}

/// Generates a deterministic float between 0.0 and 1.0 based on (x, y) coordinates.
pub fn white_noise_2d(x: i32, y: i32) -> f32 {
    // Combine x and y into a single unsigned integer using large primes
    let mut h = (x as u32).wrapping_mul(3266489909) ^ (y as u32).wrapping_mul(3449572621);

    // Mix the bits thoroughly
    h = h ^ (h >> 15);
    h = h.wrapping_mul(2246822507);
    h = h ^ (h >> 13);
    h = h.wrapping_mul(3266489909);
    h = h ^ (h >> 16);

    // Normalize to a 0.0 to 1.0 float
    h as f32 / u32::MAX as f32
}
