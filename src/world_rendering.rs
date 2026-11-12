use bevy::{prelude::*, render::render_resource::*, shader::ShaderRef};
use bevy_ecs_tilemap::prelude::*;

pub mod systems;
pub mod tile_selection;

pub const TILE_SIZE: f32 = 16.;
// Keep the whole terrain stack behind y-sorted sprites even at the northern
// world boundary. Reserve room above it for every terrain overlay.
pub const TERRAIN_FLOOR_Z: i32 =
    -(crate::world_generation::WORLD_SIZE_TILES * TILE_SIZE as i32 / 2 / 100) - 16;
pub const WATER_REFLECTION_Z: f32 = TERRAIN_FLOOR_Z as f32 + 1.5;
/// Vertical scale used for the terrain-only perspective view. Tile textures stay
/// 16x16 in the atlas; scaling their map transform avoids changing atlas slicing.
pub const PERSPECTIVE_TILE_HEIGHT_SCALE: f32 = 0.75;

/// Controls how terrain tilemaps are projected into the world.
///
/// `Perspective` keeps tile widths at their native size and compresses only their
/// vertical axis, giving the ground plane a shallower, more dimensional read.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TileRenderingMode {
    #[default]
    Standard,
    Perspective,
}

impl TileRenderingMode {
    pub const fn vertical_scale(self) -> f32 {
        match self {
            Self::Standard => 1.0,
            Self::Perspective => PERSPECTIVE_TILE_HEIGHT_SCALE,
        }
    }

    fn toggled(self) -> Self {
        match self {
            Self::Standard => Self::Perspective,
            Self::Perspective => Self::Standard,
        }
    }
}

pub struct WorldRenderingPlugin;

impl Plugin for WorldRenderingPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TilemapPlugin)
            .add_plugins(MaterialTilemapPlugin::<BasicTileMapOverlayMaterial>::default())
            .init_resource::<GlobalMaterials>()
            .init_resource::<RenderWorld>()
            .init_resource::<DirtyTiles>()
            .init_resource::<FoliageAssets>()
            .init_resource::<TileRenderingMode>()
            .add_message::<RenderChunkRequest>()
            .add_message::<DirtyTileUpdate>()
            .add_message::<DirtyFoliageUpdate>()
            .add_systems(Startup, systems::shader_startup)
            .add_systems(
                Update,
                (
                    systems::toggle_tile_rendering_mode,
                    systems::render_nearby_chunks
                        .run_if(crate::world_generation::world_is_ready)
                        .after(crate::player::player_camera::update_camera),
                    systems::cleanup_distant_chunks,
                    systems::render_chunk_requests,
                    systems::y_sort_system,
                    tile_selection::dirty_tile_message_monitor,
                    tile_selection::update_dual_grid_tiles,
                    tile_selection::dirty_foliage_update,
                )
                    .chain()
                    .after(crate::world_generation::WorldGenerationSet),
            );
    }
}

use std::collections::{HashMap, HashSet};

use crate::world_rendering::systems::FoliageAssets;

#[derive(Message)] // Use Event for modern Bevy instead of Message if applicable
pub struct RenderChunkRequest(pub IVec2);

#[derive(Message)]
pub struct DirtyTileUpdate(pub IVec2);

#[derive(Message)]
pub struct DirtyFoliageUpdate(pub IVec2);

pub struct RenderChunk {
    stone_floor_map: Entity,
    grass_map: Entity,
    lush_grass_map: Entity,
    tundra_grass_map: Entity,
    dry_grass_map: Entity,
    water_map: Entity,
    sand_map: Entity,
    dirt_map: Entity,
    stone_map: Entity,
    snow_map: Entity,
    foliage: HashMap<IVec2, Entity>,
}
impl RenderChunk {
    fn new(
        stone_floor_map: Entity,
        grass_map: Entity,
        lush_grass_map: Entity,
        tundra_grass_map: Entity,
        dry_grass_map: Entity,
        water_map: Entity,
        sand_map: Entity,
        dirt_map: Entity,
        stone_map: Entity,
        snow_map: Entity,
        foliage: HashMap<IVec2, Entity>,
    ) -> Self {
        Self {
            stone_floor_map,
            grass_map,
            lush_grass_map,
            tundra_grass_map,
            dry_grass_map,
            water_map,
            sand_map,
            dirt_map,
            stone_map,
            snow_map,
            foliage,
        }
    }
    fn despawn_all(&mut self, commands: &mut Commands) {
        commands.entity(self.stone_floor_map).despawn();
        commands.entity(self.grass_map).despawn();
        commands.entity(self.lush_grass_map).despawn();
        commands.entity(self.tundra_grass_map).despawn();
        commands.entity(self.dry_grass_map).despawn();
        commands.entity(self.water_map).despawn();
        commands.entity(self.sand_map).despawn();
        commands.entity(self.dirt_map).despawn();
        commands.entity(self.stone_map).despawn();
        commands.entity(self.snow_map).despawn();
        for item in self.foliage.iter() {
            commands.entity(*item.1).despawn();
        }
    }
}

#[derive(Resource, Default)]
pub struct RenderWorld {
    pub chunks: HashMap<IVec2, RenderChunk>,
}

impl RenderWorld {
    pub fn is_rendered(&self, chunk_pos: IVec2) -> bool {
        self.chunks.contains_key(&chunk_pos)
    }
}

#[derive(Resource, Default)]
pub struct DirtyTiles(pub HashSet<IVec2>);

#[derive(Resource, Default)]
pub struct GlobalMaterials {
    pub grass: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub lush_grass: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub tundra_grass: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub dry_grass: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub water: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub dirt: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub snow: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
}
const TILE_MAP_OVERLAY_SHADER: &str = "shaders/tile_map_overlay.wgsl";

#[derive(AsBindGroup, TypePath, Debug, Clone, Default, Asset)]
pub struct BasicTileMapOverlayMaterial {
    #[uniform(0)]
    pub scale: f32,

    #[texture(1)]
    #[sampler(2)]
    pub mask_overlay: Handle<Image>,

    #[uniform(3)]
    pub water: WaterSurfaceSettings,

    /// Linear RGB palette color at mid brightness; alpha is recolor strength.
    /// Zero strength retains the original artwork for other terrain materials.
    #[uniform(4)]
    pub grass_recolor: Vec4,
}

/// World-space controls for the flowing water overlay. Disabled on land materials.
#[derive(ShaderType, Debug, Clone)]
pub struct WaterSurfaceSettings {
    pub flow_direction: Vec2,
    /// Current speed in world pixels per second.
    pub flow_speed: f32,
    pub base_frequency: f32,
    /// One world pixel matches the pixel scale of the terrain artwork.
    pub pixel_size: f32,
    pub ridge_sharpness: f32,
    pub detail_multiplier: f32,
    pub color_levels: f32,
    /// Spacing of cells that can each contain one submerged disturbance point.
    pub turbulence_spacing: f32,
    /// Probability that a cell contains a disturbance, from zero to one.
    pub turbulence_density: f32,
    pub turbulence_radius: f32,
    pub turbulence_frequency: f32,
    pub turbulence_strength: f32,
    pub seed: f32,
    pub enabled: u32,
    pub padding: f32,
}

impl Default for WaterSurfaceSettings {
    fn default() -> Self {
        Self {
            flow_direction: Vec2::X,
            flow_speed: 22.0,
            base_frequency: 0.014,
            pixel_size: 1.0,
            ridge_sharpness: 3.0,
            detail_multiplier: 2.0,
            color_levels: 6.0,
            turbulence_spacing: 96.0,
            turbulence_density: 0.45,
            turbulence_radius: 22.0,
            turbulence_frequency: 4.5,
            turbulence_strength: 0.85,
            seed: 0.0,
            enabled: 0,
            padding: 0.0,
        }
    }
}

impl MaterialTilemap for BasicTileMapOverlayMaterial {
    fn fragment_shader() -> ShaderRef {
        TILE_MAP_OVERLAY_SHADER.into()
    }
}

// 1. Mark entities that should be dynamically y-sorted
#[derive(Component)]
pub struct YSort;

/// Moves an entity's depth-sorting pivot without moving its artwork.
/// Positive values place the pivot farther up the world Y axis.
#[derive(Component)]
pub struct YSortOffset(pub f32);
