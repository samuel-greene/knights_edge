use bevy::{prelude::*, render::render_resource::*, shader::ShaderRef, transform::TransformSystems};
use bevy_ecs_tilemap::prelude::*;

mod foliage_reflection;
pub mod systems;
pub mod tile_selection;
mod water;

pub const TILE_SIZE: f32 = 16.;
// Keep the whole terrain stack behind y-sorted sprites even at the northern
// world boundary. Reserve room above it for every terrain overlay.
pub const TERRAIN_FLOOR_Z: i32 =
    -(crate::world_generation::WORLD_SIZE_TILES * TILE_SIZE as i32 / 2 / 100) - 16;
pub const WATER_SURFACE_Z: i32 = TERRAIN_FLOOR_Z + 3;
pub const WATER_REFLECTION_Z: f32 = WATER_SURFACE_Z as f32 + 0.5;
const PAINTED_WATER_SURFACE_Z: i32 = TERRAIN_FLOOR_Z + 10;
const WATER_MASK_ATLAS: &str = "tilesets/water_tile_set_masked.png";

pub(crate) fn water_surface_z_at(
    world: &crate::world_generation::PhysicalWorld,
    tile: IVec2,
) -> f32 {
    if world.has_painted_water(tile) {
        PAINTED_WATER_SURFACE_Z as f32
    } else {
        WATER_SURFACE_Z as f32
    }
}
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
                    systems::spawn_painted_water_tilemaps,
                    tile_selection::update_dual_grid_tiles,
                    water::refresh_water_flow_textures
                        .run_if(crate::world_generation::world_is_ready),
                    tile_selection::dirty_foliage_update,
                )
                    .chain()
                    .after(crate::player::player_camera::zoom_camera)
                    .after(crate::world_generation::WorldGenerationSet),
            )
            .add_systems(
                PostUpdate,
                foliage_reflection::update_foliage_reflections.before(TransformSystems::Propagate),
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
    painted_water_map: Option<Entity>,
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
            painted_water_map: None,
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
        if let Some(water) = self.painted_water_map {
            commands.entity(water).despawn();
        }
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

    /// RG: shared grid-corner velocity; B: water occupancy at each tile center.
    #[texture(5, sample_type = "float", filterable = false)]
    pub water_flow: Handle<Image>,
}

/// World-space controls for the flowing water overlay. Disabled on land materials.
#[derive(ShaderType, Debug, Clone)]
pub struct WaterSurfaceSettings {
    /// Tile-space origin of the chunk's corner-flow texture.
    pub flow_origin: Vec2,
    pub tile_size: f32,
    /// Current speed in world pixels per second.
    pub flow_speed: f32,
    pub base_frequency: f32,
    /// Sampling blocks in world units, independent of camera movement.
    pub pixel_size: f32,
    pub ridge_sharpness: f32,
    pub detail_multiplier: f32,
    pub color_levels: f32,
    pub cycle_duration: f32,
    /// Undo terrain projection before sampling the physical flow grid.
    pub vertical_scale: f32,
    pub enabled: u32,
    /// Width in world units and opacity of the animated white shoreline rim.
    pub shore_foam_width: f32,
    pub shore_foam_strength: f32,
    /// Surface opacity; shoreline foam becomes opaque independently.
    pub opacity: f32,
    pub padding: f32,
}

impl Default for WaterSurfaceSettings {
    fn default() -> Self {
        Self {
            flow_origin: Vec2::ZERO,
            tile_size: TILE_SIZE,
            flow_speed: 5.0,
            base_frequency: 11.0 / 256.0,
            pixel_size: 1.25,
            ridge_sharpness: 3.0,
            detail_multiplier: 3.0,
            color_levels: 5.0,
            cycle_duration: 5.0,
            vertical_scale: 1.0,
            enabled: 0,
            shore_foam_width: 16.0,
            shore_foam_strength: 3.0,
            opacity: 0.30,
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
