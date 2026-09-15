use bevy::{prelude::*, render::render_resource::*, shader::ShaderRef};
use bevy_ecs_tilemap::prelude::*;

pub mod systems;
pub mod tile_selection;

pub const TILE_SIZE: f32 = 16.;

pub struct WorldRenderingPlugin;

impl Plugin for WorldRenderingPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins(TilemapPlugin)
            .add_plugins(MaterialTilemapPlugin::<BasicTileMapOverlayMaterial>::default())

            .init_resource::<GlobalMaterials>()
            .init_resource::<RenderWorld>()
            .init_resource::<DirtyTiles>()
            .init_resource::<FoliageAssets>()

            .add_message::<RenderChunkRequest>()
            .add_message::<DirtyTileUpdate>()
            .add_message::<DirtyFoliageUpdate>()

            .add_systems(Startup, 
                systems::shader_startup
            )
            .add_systems(Update, (
                // systems::update_shader_time,
                systems::render_nearby_chunks,
                systems::cleanup_distant_chunks,
                systems::render_chunk_requests,
                systems::y_sort_system,
                tile_selection::dirty_tile_message_monitor,
                tile_selection::update_dual_grid_tiles,
                tile_selection::dirty_foliage_update,
            ).chain());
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
    grass_map: Entity,
    lush_grass_map: Entity,
    water_map: Entity,
    sand_map: Entity,
    dirt_map: Entity,
    stone_map: Entity,
    snow_map: Entity,
    foliage: HashMap<IVec2, Entity>
}
impl RenderChunk {
    fn new(grass_map: Entity, lush_grass_map: Entity, water_map: Entity, sand_map: Entity, dirt_map: Entity, stone_map: Entity, snow_map: Entity, foliage: HashMap<IVec2, Entity>) -> Self {
        Self { grass_map, lush_grass_map, water_map, sand_map, dirt_map, stone_map, snow_map, foliage }
    }
    fn despawn_all(&mut self, commands: &mut Commands) {
        commands.entity(self.grass_map).despawn();
        commands.entity(self.lush_grass_map).despawn();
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
    pub water: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub dirt: MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    pub snow: MaterialTilemapHandle<BasicTileMapOverlayMaterial>
}
const TILE_MAP_OVERLAY_SHADER: &str = "shaders/tile_map_overlay.wgsl";


#[derive(AsBindGroup, TypePath, Debug, Clone, Default, Asset)]
pub struct BasicTileMapOverlayMaterial {
    #[uniform(0)]
    pub scale: f32,
    
    #[texture(1)]
    #[sampler(2)]
    pub mask_overlay: Handle<Image>,
}

impl MaterialTilemap for BasicTileMapOverlayMaterial {
    fn fragment_shader() -> ShaderRef {
        TILE_MAP_OVERLAY_SHADER.into()
    }
}

// 1. Mark entities that should be dynamically y-sorted
#[derive(Component)]
pub struct YSort;