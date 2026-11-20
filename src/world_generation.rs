use std::collections::HashMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::foliage::BerryGrowth;

mod archipelago;
mod elevation;
mod flow;
mod systems;
pub mod templates;
mod tiny_world;

use templates::{TemplateCell, TemplateProp, TemplateTile, WorldTemplates};

// CONSTS
// pub const TILE_SIZE: f32 = 16.;
/// How large (in tiles) an individual chunk is.
pub const CHUNK_SIZE: u32 = 8;
/// How large (in tiles) an individual chunk is, in usize.
pub const CHUNK_SIZE_USIZE: usize = CHUNK_SIZE as usize;
/// Ocean-floor level and highest terrain level after final quantization.
pub const MIN_ELEVATION: i32 = -8;
pub const MAX_ELEVATION: i32 = 128;
/// Side length of the finite, generated world in tiles.
pub const WORLD_SIZE_TILES: i32 = 4096;
/// Number of generated chunks along each side of the world.
pub const WORLD_CHUNKS_PER_AXIS: i32 = WORLD_SIZE_TILES / CHUNK_SIZE as i32;
/// World coordinates are centered around the player's starting position.
pub const WORLD_MIN_CHUNK: i32 = -WORLD_CHUNKS_PER_AXIS / 2;
pub const WORLD_MAX_CHUNK: i32 = WORLD_MIN_CHUNK + WORLD_CHUNKS_PER_AXIS - 1;

/// Select the normal archipelago, a small test map, or the ocean editor canvas.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum WorldGenerationMode {
    #[default]
    Archipelago,
    Debug,
    Ocean,
}

impl WorldGenerationMode {
    pub fn from_args<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        args.into_iter()
            .fold(Self::default(), |mode, arg| match arg.as_ref() {
                "--debug-world" => Self::Debug,
                "--ocean-world" => Self::Ocean,
                _ => mode,
            })
    }

    pub fn chunks_per_axis(self) -> i32 {
        match self {
            Self::Archipelago | Self::Ocean => WORLD_CHUNKS_PER_AXIS,
            Self::Debug => tiny_world::SIZE_TILES / CHUNK_SIZE as i32,
        }
    }

    pub fn minimum_chunk(self) -> i32 {
        -self.chunks_per_axis() / 2
    }

    pub fn maximum_chunk(self) -> i32 {
        self.minimum_chunk() + self.chunks_per_axis() - 1
    }

    pub fn chunk_position(self, index: usize) -> IVec2 {
        let side = self.chunks_per_axis() as usize;
        IVec2::new(
            self.minimum_chunk() + (index % side) as i32,
            self.minimum_chunk() + (index / side) as i32,
        )
    }
}

pub fn world_has_demo_props(mode: Option<Res<WorldGenerationMode>>) -> bool {
    mode.is_none_or(|mode| *mode != WorldGenerationMode::Ocean)
}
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
    BerryBush,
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
    /// Inland channels and the lake basins formed along them.
    River,
}

#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chunk {
    /// Whole terrain levels, generated within MIN_ELEVATION..=MAX_ELEVATION.
    pub elevation: [[i32; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    pub tiles: [[TileType; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    pub foliage: [[Option<FoliageType>; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    pub biome: [[BiomeType; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
}

static OCEAN_CHUNK: Chunk = Chunk {
    elevation: [[MIN_ELEVATION; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
    biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
};

#[derive(Resource, Default)]
pub struct PhysicalWorld {
    chunks: HashMap<IVec2, Chunk>,
    /// Planted bushes and harvested bushes retain their dates while unrendered.
    berry_growth: HashMap<IVec2, BerryGrowth>,
    /// Unedited ocean chunks share one flat chunk and are materialized on write.
    ocean_canvas: bool,
    /// The bed beneath water added by a generated template.
    painted_water_beds: HashMap<IVec2, TileType>,
    /// One entry per generated footprint tile, with an optional decorative sprite.
    placed_templates: HashMap<IVec2, Option<TemplateProp>>,
    pub(crate) template_preview: HashMap<IVec2, TemplateCell>,
    river_flow: HashMap<IVec2, Vec2>,
    river_channels: HashMap<IVec2, systems::RiverChannelNode>,
    river_channel_tiles: HashMap<IVec2, IVec2>,
    corner_flows: HashMap<IVec2, flow::CornerFlowChunk>,
    flow_revision: u64,
}
impl PhysicalWorld {
    /// Chunks stored in memory. The ocean canvas also has implicit chunks.
    pub fn iter_chunks(&self) -> &HashMap<IVec2, Chunk> {
        &self.chunks
    }

    pub fn is_ocean_canvas(&self) -> bool {
        self.ocean_canvas
    }

    fn is_implicit_ocean(&self, chunk: IVec2) -> bool {
        self.ocean_canvas
            && (WORLD_MIN_CHUNK..=WORLD_MAX_CHUNK).contains(&chunk.x)
            && (WORLD_MIN_CHUNK..=WORLD_MAX_CHUNK).contains(&chunk.y)
    }

    pub fn chunk(&self, chunk: IVec2) -> Option<&Chunk> {
        self.chunks
            .get(&chunk)
            .or_else(|| self.is_implicit_ocean(chunk).then_some(&OCEAN_CHUNK))
    }

    fn chunk_mut(&mut self, chunk: IVec2) -> Option<&mut Chunk> {
        if self.is_implicit_ocean(chunk) {
            return Some(self.chunks.entry(chunk).or_insert(OCEAN_CHUNK));
        }
        self.chunks.get_mut(&chunk)
    }

    pub fn chunk_exists(&self, chunk_pos: IVec2) -> bool {
        self.chunk(chunk_pos).is_some()
    }
    pub fn insert_chunk(&mut self, chunk_pos: IVec2, chunk: Chunk) {
        self.chunks.insert(chunk_pos, chunk);
        self.invalidate_water_flow(chunk_pos);
    }
    pub fn remove_chunk(&mut self, chunk_pos: IVec2) {
        self.chunks.remove(&chunk_pos);
        self.berry_growth
            .retain(|tile, _| tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos);
        self.template_preview
            .retain(|tile, _| tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos);
        self.painted_water_beds
            .retain(|tile, _| tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos);
        self.placed_templates
            .retain(|tile, _| tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos);
        self.invalidate_water_flow(chunk_pos);
        self.river_flow
            .retain(|tile, _| tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos);
        self.river_channels
            .retain(|tile, _| tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos);
        self.river_channel_tiles.retain(|tile, center| {
            tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos
                && center.div_euclid(IVec2::splat(CHUNK_SIZE as i32)) != chunk_pos
        });
    }
    /// Removes foliage at the specified tile
    pub fn remove_foliage(&mut self, tile_pos: IVec2) {
        self.berry_growth.remove(&tile_pos);
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        if let Some(chunk_data) = self.chunks.get_mut(&chunk) {
            chunk_data.foliage[local.y as usize][local.x as usize] = None;
        }
    }
    pub fn get_foliage(&self, tile_pos: IVec2) -> Option<FoliageType> {
        if let Some(cell) = self.foliage_preview(tile_pos) {
            return cell.foliage();
        }
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.chunk(chunk)
            .map(|c| c.foliage[local.y as usize][local.x as usize])?
    }

    pub(crate) fn foliage_preview(&self, tile_pos: IVec2) -> Option<&TemplateCell> {
        self.template_preview
            .get(&tile_pos)
            .filter(|cell| cell.affects_prop())
    }

    pub(crate) fn berry_growth(&self, tile_pos: IVec2) -> Option<BerryGrowth> {
        (self.get_foliage(tile_pos) == Some(FoliageType::BerryBush)).then(|| {
            self.berry_growth
                .get(&tile_pos)
                .copied()
                .unwrap_or_else(|| BerryGrowth::wild(tile_pos))
        })
    }

    pub(crate) fn set_berry_bush(&mut self, tile_pos: IVec2, growth: BerryGrowth) {
        if self.base_tile(tile_pos).is_none() {
            return;
        }
        self.set_foliage(tile_pos, FoliageType::BerryBush);
        self.berry_growth.insert(tile_pos, growth);
    }

    pub fn set_foliage(&mut self, tile_pos: IVec2, foliage_type: FoliageType) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        // Safely attempt to get a mutable reference to the target chunk
        if let Some(chunk_data) = self.chunk_mut(chunk) {
            chunk_data.foliage[local.y as usize][local.x as usize] = Some(foliage_type);
            if foliage_type != FoliageType::BerryBush {
                self.berry_growth.remove(&tile_pos);
            }
        } else {
            warn!(
                "Attemping to set foliage: {:?} at: {:?} into an unloaded chunk at: {:?}",
                foliage_type, local, chunk
            )
        }
    }
    pub fn get_tile(&self, tile_pos: IVec2) -> Option<TileType> {
        self.template_preview
            .get(&tile_pos)
            .and_then(TemplateCell::surface)
            .or_else(|| self.base_tile(tile_pos))
    }

    pub(crate) fn base_tile(&self, tile_pos: IVec2) -> Option<TileType> {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.chunk(chunk)
            .map(|c| c.tiles[local.y as usize][local.x as usize])
    }

    pub fn has_template_at(&self, tile_pos: IVec2) -> bool {
        self.placed_templates.contains_key(&tile_pos)
    }

    pub fn has_painted_water(&self, tile_pos: IVec2) -> bool {
        self.template_preview
            .get(&tile_pos)
            .is_some_and(|cell| cell.water)
            || self.painted_water_beds.contains_key(&tile_pos)
    }

    pub fn get_ground_tile(&self, tile_pos: IVec2) -> Option<TileType> {
        let ground = self
            .template_preview
            .get(&tile_pos)
            .and_then(|cell| cell.ground)
            .or_else(|| self.painted_water_beds.get(&tile_pos).copied())
            .or_else(|| self.base_tile(tile_pos))?;
        Some(match ground {
            TileType::Water if self.get_biome(tile_pos) == Some(BiomeType::River) => TileType::Dirt,
            TileType::Water => TileType::Sand,
            ground => ground,
        })
    }

    pub fn get_template_sprite(&self, tile_pos: IVec2) -> Option<&str> {
        self.template_prop(tile_pos).and_then(TemplateProp::sprite)
    }

    pub fn template_prop(&self, tile_pos: IVec2) -> Option<&TemplateProp> {
        if let Some(cell) = self.foliage_preview(tile_pos) {
            return cell.prop.as_ref();
        }
        self.placed_templates
            .get(&tile_pos)
            .and_then(Option::as_ref)
    }

    fn place_template(&mut self, origin: IVec2, tiles: &[TemplateTile]) {
        for tile in tiles {
            let position = origin + IVec2::from_array(tile.offset);
            if let Some(ground) = tile.cell.ground {
                self.set_tile(position, ground);
            }
            if tile.cell.water
                && let Some(bed) = self.get_ground_tile(position)
            {
                self.set_tile(position, TileType::Water);
                self.painted_water_beds.insert(position, bed);
            }
            if let Some(foliage) = tile.cell.foliage() {
                self.set_foliage(position, foliage);
            } else if tile.cell.affects_prop() {
                self.remove_foliage(position);
            }
            self.placed_templates.insert(
                position,
                tile.cell
                    .prop
                    .clone()
                    .filter(|prop| prop.sprite().is_some()),
            );
        }
    }
    pub fn set_tile(&mut self, tile_pos: IVec2, tile_type: TileType) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        // Safely attempt to get a mutable reference to the target chunk
        if let Some(chunk_data) = self.chunk_mut(chunk) {
            let was_water = chunk_data.tiles[local.y as usize][local.x as usize] == TileType::Water;
            chunk_data.tiles[local.y as usize][local.x as usize] = tile_type;
            if tile_type != TileType::Water {
                self.painted_water_beds.remove(&tile_pos);
            }
            if was_water != (tile_type == TileType::Water) {
                self.river_flow.remove(&tile_pos);
                self.river_channel_tiles.remove(&tile_pos);
                if self.river_channels.remove(&tile_pos).is_some() {
                    self.river_channel_tiles
                        .retain(|_, center| *center != tile_pos);
                }
                self.invalidate_water_flow(chunk);
            }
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
        self.chunk(chunk)
            .map(|c| c.biome[local.y as usize][local.x as usize])
    }

    /// Sets the biome type at the specified tile position.
    pub fn set_biome(&mut self, tile_pos: IVec2, biome_type: BiomeType) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        if let Some(chunk_data) = self.chunk_mut(chunk) {
            chunk_data.biome[local.y as usize][local.x as usize] = biome_type;
        } else {
            warn!(
                "Attempting to set biome: {:?} at: {:?} of an unloaded chunk at: {:?}",
                biome_type, local, chunk
            );
        }
    }

    /// Gets the elevation at the specified tile position.
    pub fn get_elevation(&self, tile_pos: IVec2) -> Option<i32> {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));
        self.chunk(chunk)
            .map(|c| c.elevation[local.y as usize][local.x as usize])
    }

    /// Sets an elevation, clamped to within one level of every loaded neighbor,
    /// including diagonals. Generated terrain is constrained before gameplay.
    pub fn set_elevation(&mut self, tile_pos: IVec2, elevation: i32) {
        let chunk = tile_pos.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
        let local = tile_pos.rem_euclid(IVec2::splat(CHUNK_SIZE as i32));

        let mut minimum = i32::MIN;
        let mut maximum = i32::MAX;
        for y in -1..=1 {
            for x in -1..=1 {
                if x == 0 && y == 0 {
                    continue;
                }
                if let Some(neighbor) = self.get_elevation(tile_pos + IVec2::new(x, y)) {
                    minimum = minimum.max(neighbor.saturating_sub(1));
                    maximum = maximum.min(neighbor.saturating_add(1));
                }
            }
        }
        if minimum > maximum {
            warn!("Cannot set elevation at {tile_pos:?}: neighboring slopes are unconstrained");
            return;
        }
        if let Some(chunk_data) = self.chunk_mut(chunk) {
            chunk_data.elevation[local.y as usize][local.x as usize] =
                elevation.clamp(minimum, maximum);
            self.invalidate_water_flow(chunk);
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
    Heights,
    Smoothing,
    Terrain,
    Rivers,
    WaterFlow,
    Props,
    Ready,
}

#[derive(Resource, Debug)]
pub struct WorldGenerationProgress {
    pub phase: GenerationPhase,
    pub prepared_chunks: usize,
    pub generated_chunks: usize,
    pub total_chunks: usize,
    pub carved_rivers: usize,
    pub flow_chunks: usize,
    pub total_rivers: usize,
    pub populated_chunks: usize,
}

impl Default for WorldGenerationProgress {
    fn default() -> Self {
        Self {
            phase: GenerationPhase::Preparing,
            prepared_chunks: 0,
            generated_chunks: 0,
            total_chunks: (WORLD_CHUNKS_PER_AXIS * WORLD_CHUNKS_PER_AXIS) as usize,
            carved_rivers: 0,
            flow_chunks: 0,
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
        WorldGenerationMode::Archipelago.chunk_position(index)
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
            .insert_resource(WorldTemplates::load())
            .init_resource::<WorldGenerationMode>()
            .init_resource::<GeneratedChunkEntities>()
            .init_resource::<WorldGenerationProgress>()
            .init_resource::<GenerationFrameBudget>()
            .add_systems(
                Startup,
                systems::initialize_world.after(crate::noise::init_noise_resources),
            )
            .add_systems(
                Update,
                systems::advance_world_generation
                    .in_set(WorldGenerationSet)
                    .run_if(|progress: Res<WorldGenerationProgress>| !progress.is_ready()),
            );
    }
}
