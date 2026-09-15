use bevy::prelude::*;
use fastnoise_lite::*;

use crate::world_generation::{CHUNK_SIZE, CHUNK_SIZE_USIZE};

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
    river_noise: FastNoiseLite,
    dirt_patch_noise: FastNoiseLite,
    temperature_noise: FastNoiseLite,
    moisture_noise: FastNoiseLite,
}
impl WorldNoiseFunctions {
    pub fn gen_chunk_height(&self, chunk_coord: IVec2) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.;  CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        // Sample noise pixels
        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                let offset_x = (self.seed.wrapping_mul(1619) % 100000) as f32;
                let offset_y = (self.seed.wrapping_mul(31337) % 100000) as f32;

                let global_x = chunk_coord.x as f32 * CHUNK_SIZE as f32 + x as f32 + offset_x;
                let global_y = chunk_coord.y as f32 * CHUNK_SIZE as f32 + y as f32 + offset_y;
                // Domain warp
                let (dx, dy) = self.elevation_noise.domain_warp_2d(global_x, global_y);
                
                let negative_1_to_1 = self.elevation_noise.get_noise_2d(dx, dy);
                // Remap the -1..1 range data to the 0..1 range:
                // noise_data[y][x] = (negative_1_to_1 + 1.) / 2.;
                noise_data[y][x] = negative_1_to_1 * 128.;
            }
        }
        noise_data
    }
    pub fn gen_chunk_temperature(&self, chunk_coord: IVec2) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.;  CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        // Sample noise pixels
        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                // Domain warp
                let global_x = chunk_coord.x as f32 * CHUNK_SIZE as f32 + x as f32;
                let global_y = chunk_coord.y as f32 * CHUNK_SIZE as f32 + y as f32;
                let (dx, dy) = self.temperature_noise.domain_warp_2d(global_x, global_y);
                
                let negative_1_to_1 = self.temperature_noise.get_noise_2d(dx, dy);
                // Remap the -1..1 range data to the 0..1 range:
                noise_data[y][x] = (negative_1_to_1 + 1.) / 2.;
            }
        }
        noise_data
    }

    pub fn gen_chunk_moisture(&self, chunk_coord: IVec2) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.;  CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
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
    pub fn gen_chunk_rivers(&self, chunk_coord: IVec2) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.;  CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
        // Sample noise pixels
        for x in 0..CHUNK_SIZE_USIZE {
            for y in 0..CHUNK_SIZE_USIZE {
                // Domain warp
                let global_x = chunk_coord.x as f32 * CHUNK_SIZE as f32 + x as f32;
                let global_y = chunk_coord.y as f32 * CHUNK_SIZE as f32 + y as f32;
                let (dx, dy) = self.river_noise.domain_warp_2d(global_x, global_y);
                
                let negative_1_to_1 = self.river_noise.get_noise_2d(dx, dy);
                // Remap the -1..1 range data to the 0..1 range:
                noise_data[y][x] = (negative_1_to_1 + 1.) / 2.;
            }
        }
        noise_data
    }
    pub fn gen_chunk_dirt_patches(&self, chunk_coord: IVec2) -> [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE] {
        let mut noise_data = [[0.;  CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE];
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
}

fn init_noise_resources(
    mut commands: Commands
) {
    let seed = 1000;
    let mut elevation_noise = FastNoiseLite::with_seed(seed);
    elevation_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    elevation_noise.set_frequency(Some(0.001));

    elevation_noise.set_fractal_type(Some(FractalType::FBm));
    elevation_noise.set_fractal_octaves(Some(5));
    elevation_noise.set_fractal_lacunarity(Some(2.0));
    elevation_noise.set_fractal_gain(Some(0.5));
    elevation_noise.set_fractal_weighted_strength(Some(0.0));

    elevation_noise.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
    elevation_noise.set_domain_warp_amp(Some(78.0));

    let mut temperature_noise = FastNoiseLite::with_seed(seed + 1);
    temperature_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    temperature_noise.set_frequency(Some(0.005));

    temperature_noise.set_fractal_type(Some(FractalType::FBm));
    temperature_noise.set_fractal_octaves(Some(5));
    temperature_noise.set_fractal_lacunarity(Some(2.0));
    temperature_noise.set_fractal_gain(Some(0.5));
    temperature_noise.set_fractal_weighted_strength(Some(0.0));

    temperature_noise.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
    temperature_noise.set_domain_warp_amp(Some(78.0));

    let mut moisture_noise = FastNoiseLite::with_seed(seed + 2);
    moisture_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    moisture_noise.set_frequency(Some(0.005));

    moisture_noise.set_fractal_type(Some(FractalType::FBm));
    moisture_noise.set_fractal_octaves(Some(5));
    moisture_noise.set_fractal_lacunarity(Some(2.0));
    moisture_noise.set_fractal_gain(Some(0.5));
    moisture_noise.set_fractal_weighted_strength(Some(0.0));

    moisture_noise.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
    moisture_noise.set_domain_warp_amp(Some(78.0));

    let mut river_noise = FastNoiseLite::with_seed(seed);
    river_noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    river_noise.set_frequency(Some(0.01));

    river_noise.set_fractal_type(Some(FractalType::Ridged));
    river_noise.set_fractal_octaves(Some(2));
    river_noise.set_fractal_lacunarity(Some(1.49));
    river_noise.set_fractal_gain(Some(55.87));
    river_noise.set_fractal_weighted_strength(Some(0.03));

    river_noise.set_domain_warp_type(Some(DomainWarpType::OpenSimplex2Reduced));
    river_noise.set_domain_warp_amp(Some(646.0));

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

    commands.insert_resource(
        WorldNoiseFunctions {
            seed,
            elevation_noise,
            river_noise,
            dirt_patch_noise,
            temperature_noise,
            moisture_noise,
        }
    );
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