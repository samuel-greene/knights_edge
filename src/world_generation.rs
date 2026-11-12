use std::collections::HashMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

mod archipelago;
mod systems;

// CONSTS
// pub const TILE_SIZE: f32 = 16.;
/// How large (in tiles) an individual chunk is.
pub const CHUNK_SIZE: u32 = 8;
/// How large (in tiles) an individual chunk is, in usize.
pub const CHUNK_SIZE_USIZE: usize = CHUNK_SIZE as usize;
/// Side length of the finite, generated world in tiles.
pub const WORLD_SIZE_TILES: i32 = 2048;
/// Number of generated chunks along each side of the world.
pub const WORLD_CHUNKS_PER_AXIS: i32 = WORLD_SIZE_TILES / CHUNK_SIZE as i32;
/// World coordinates are centered around the player's starting position.
pub const WORLD_MIN_CHUNK: i32 = -WORLD_CHUNKS_PER_AXIS / 2;
pub const WORLD_MAX_CHUNK: i32 = WORLD_MIN_CHUNK + WORLD_CHUNKS_PER_AXIS - 1;
/// Render chunk sizes are set to 4 render chunks per user specified chunk.
// const RENDER_CHUNK_SIZE: u32 = CHUNK_SIZE * 2;

/// ### TileType
/// Types:
/// - Grass
/// - Dirt
/// - Stone
/// - Water
#[derive(Component, Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileType {
    Grass,
    LushGrass,
    Water,
    Sand,
    Dirt,
    Stone,
    Snow,
    TundraGrass,
    DryGrass,
}

#[derive(Component, Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FoliageType {
    BirchTree,
    OakTree,
    SpruceTree,
    PinkFlower,
    Dandelion,
    SmallCactus,
    SmallFlowers,
    TallGrass,
    DenseGrass,
    DeadGrass,
    Stone,
}

#[derive(Component, Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BiomeType {
    Ocean,
    Beach,
    ScorchedDesert,
    Desert,
    DryScrub,
    Tundra,
    Taiga,
    Plains,
    Forest,
    Snow, // Or Taiga/Tundra
}

#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chunk {
    pub elevation: [[f32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    pub tiles: [[TileType; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    pub foliage: [[Option<FoliageType>; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    pub biome: [[BiomeType; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
}

#[derive(Resource, Default)]
pub struct PhysicalWorld {
    chunks: HashMap<IVec2, Chunk>,
}
impl PhysicalWorld {
    pub fn iter_chunks(&self) -> &HashMap<IVec2, Chunk> {
        &self.chunks
    }
    pub fn chunk_exists(&self, chunk_pos: IVec2) -> bool {
        self.chunks.contains_key(&chunk_pos)
    }
    pub fn insert_chunk(&mut self, chunk_pos: IVec2, chunk: Chunk) {
        self.chunks.insert(chunk_pos, chunk);
    }
    pub fn remove_chunk(&mut self, chunk_pos: IVec2) {
        self.chunks.remove(&chunk_pos);
    }
    /// Removes foliage at the specified tile
    pub fn remove_foliage(&mut self, tile_pos: IVec2) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        if let Some(chunk_data) = self.chunks.get_mut(&chunk) {
            chunk_data.foliage[local.y as usize][local.x as usize] = None;
        }
    }
    pub fn get_foliage(&self, tile_pos: IVec2) -> Option<FoliageType> {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.chunks
            .get(&chunk)
            .map(|c| c.foliage[local.y as usize][local.x as usize])?
    }
    pub fn set_foliage(&mut self, tile_pos: IVec2, foliage_type: FoliageType) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        // Safely attempt to get a mutable reference to the target chunk
        if let Some(chunk_data) = self.chunks.get_mut(&chunk) {
            chunk_data.foliage[local.y as usize][local.x as usize] = Some(foliage_type);
        } else {
            warn!(
                "Attemping to set foliage: {:?} at: {:?} into an unloaded chunk at: {:?}",
                foliage_type, local, chunk
            )
        }
    }
    pub fn get_tile(&self, tile_pos: IVec2) -> Option<TileType> {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.chunks
            .get(&chunk)
            .map(|c| c.tiles[local.y as usize][local.x as usize])
    }
    pub fn set_tile(&mut self, tile_pos: IVec2, tile_type: TileType) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        // Safely attempt to get a mutable reference to the target chunk
        if let Some(chunk_data) = self.chunks.get_mut(&chunk) {
            chunk_data.tiles[local.y as usize][local.x as usize] = tile_type;
        } else {
            warn!(
                "Attemping to set tile: {:?} at: {:?} of an unloaded chunk at: {:?}",
                tile_type, local, chunk
            )
        }
    }
    /// Gets the biome type at the specified tile position.
    pub fn get_biome(&self, tile_pos: IVec2) -> Option<BiomeType> {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.chunks
            .get(&chunk)
            .map(|c| c.biome[local.y as usize][local.x as usize])
    }

    /// Sets the biome type at the specified tile position.
    pub fn set_biome(&mut self, tile_pos: IVec2, biome_type: BiomeType) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        if let Some(chunk_data) = self.chunks.get_mut(&chunk) {
            chunk_data.biome[local.y as usize][local.x as usize] = biome_type;
        } else {
            warn!(
                "Attempting to set biome: {:?} at: {:?} of an unloaded chunk at: {:?}",
                biome_type, local, chunk
            );
        }
    }

    /// Gets the elevation at the specified tile position.
    pub fn get_elevation(&self, tile_pos: IVec2) -> Option<f32> {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.chunks
            .get(&chunk)
            .map(|c| c.elevation[local.y as usize][local.x as usize])
    }

    /// Sets the elevation at the specified tile position.
    pub fn set_elevation(&mut self, tile_pos: IVec2, elevation: f32) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        if let Some(chunk_data) = self.chunks.get_mut(&chunk) {
            chunk_data.elevation[local.y as usize][local.x as usize] = elevation;
        } else {
            warn!(
                "Attempting to set elevation: {:?} at: {:?} of an unloaded chunk at: {:?}",
                elevation, local, chunk
            );
        }
    }

    /// Finds the closest foliage of a specific type within a given radius.
    /// Uses Euclidean distance squared to find the absolute closest target.
    pub fn get_closest_foliage_of_type(
        &self,
        start_pos: IVec2,
        target_type: FoliageType,
        max_radius: i32,
    ) -> Option<IVec2> {
        let mut closest_pos = None;
        let mut min_dist_sq = i32::MAX;

        for dx in -max_radius..=max_radius {
            for dy in -max_radius..=max_radius {
                let dist_sq = dx * dx + dy * dy;

                if dist_sq > max_radius * max_radius {
                    continue;
                }

                let check_pos = start_pos + IVec2::new(dx, dy);

                if let Some(foliage) = self.get_foliage(check_pos) {
                    if foliage == target_type && dist_sq < min_dist_sq {
                        min_dist_sq = dist_sq;
                        closest_pos = Some(check_pos);
                    }
                }
            }
        }

        closest_pos
    }

    /// Similar to the foliage check, but for tile types.
    pub fn get_closest_tile_of_type(
        &self,
        start_pos: IVec2,
        target_type: TileType,
        max_radius: i32,
    ) -> Option<IVec2> {
        let mut closest_pos = None;
        let mut min_dist_sq = i32::MAX;

        for dx in -max_radius..=max_radius {
            for dy in -max_radius..=max_radius {
                let dist_sq = dx * dx + dy * dy;

                if dist_sq > max_radius * max_radius {
                    continue;
                }

                let check_pos = start_pos + IVec2::new(dx, dy);

                if let Some(tile) = self.get_tile(check_pos) {
                    if tile == target_type && dist_sq < min_dist_sq {
                        min_dist_sq = dist_sq;
                        closest_pos = Some(check_pos);
                    }
                }
            }
        }

        closest_pos
    }
}

/// Entities spawned as part of procedural chunk generation, keyed by their owner chunk.
/// The world is finite, so these remain available for the lifetime of the session.
#[derive(Resource, Default)]
pub struct GeneratedChunkEntities {
    pub entities: HashMap<IVec2, Vec<Entity>>,
}

/// The complete world is prepared before gameplay, while the UI keeps drawing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum GenerationPhase {
    #[default]
    Preparing,
    Terrain,
    Rivers,
    Props,
    Ready,
}

#[derive(Resource, Debug)]
pub struct WorldGenerationProgress {
    pub phase: GenerationPhase,
    pub generated_chunks: usize,
    pub total_chunks: usize,
    pub carved_rivers: usize,
    pub total_rivers: usize,
    pub populated_chunks: usize,
}

impl Default for WorldGenerationProgress {
    fn default() -> Self {
        Self {
            phase: GenerationPhase::Preparing,
            generated_chunks: 0,
            total_chunks: (WORLD_CHUNKS_PER_AXIS * WORLD_CHUNKS_PER_AXIS) as usize,
            carved_rivers: 0,
            total_rivers: 0,
            populated_chunks: 0,
        }
    }
}

impl WorldGenerationProgress {
    pub fn is_ready(&self) -> bool {
        self.phase == GenerationPhase::Ready
    }

    /// Stable scan order shared by generation and the live F3 chunk map.
    pub fn chunk_position(index: usize) -> IVec2 {
        IVec2::new(
            WORLD_MIN_CHUNK + (index % WORLD_CHUNKS_PER_AXIS as usize) as i32,
            WORLD_MIN_CHUNK + (index / WORLD_CHUNKS_PER_AXIS as usize) as i32,
        )
    }
}

/// Optional for small standalone apps/tests that supply an already-built world.
pub fn world_is_ready(progress: Option<Res<WorldGenerationProgress>>) -> bool {
    progress.is_none_or(|progress| progress.is_ready())
}

#[derive(Resource)]
struct GenerationFrameBudget {
    max_chunks: usize,
    duration: std::time::Duration,
}

impl Default for GenerationFrameBudget {
    fn default() -> Self {
        Self {
            max_chunks: 512,
            duration: std::time::Duration::from_millis(8),
        }
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldGenerationSet;

pub struct WorldGenerationPlugin;

impl Plugin for WorldGenerationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PhysicalWorld>()
            .init_resource::<GeneratedChunkEntities>()
            .init_resource::<WorldGenerationProgress>()
            .init_resource::<GenerationFrameBudget>()
            .add_systems(
                Startup,
                systems::initialize_archipelago.after(crate::noise::init_noise_resources),
            )
            .add_systems(
                Update,
                systems::advance_world_generation
                    .in_set(WorldGenerationSet)
                    .run_if(|progress: Res<WorldGenerationProgress>| !progress.is_ready()),
            );
    }
}
