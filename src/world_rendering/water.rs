use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};
use bevy_ecs_tilemap::prelude::MaterialTilemapHandle;

use super::{BasicTileMapOverlayMaterial, TileRenderingMode};
use crate::world_generation::{CHUNK_SIZE, MIN_ELEVATION, PhysicalWorld, TileType};

// Dual-grid artwork extends half a tile beyond the logical chunk. One halo
// column/row lets it interpolate the neighboring physical tile's four corners.
const FLOW_TEXTURE_SIZE: u32 = CHUNK_SIZE + 2;

#[derive(Component)]
pub(super) struct WaterFlowMap(pub IVec2);

fn flow_texture_data(world: &PhysicalWorld, chunk: IVec2) -> Vec<u8> {
    let mut data = Vec::with_capacity((FLOW_TEXTURE_SIZE * FLOW_TEXTURE_SIZE * 16) as usize);
    let origin = chunk * CHUNK_SIZE as i32;
    for y in 0..FLOW_TEXTURE_SIZE {
        for x in 0..FLOW_TEXTURE_SIZE {
            let tile = origin + IVec2::new(x as i32, y as i32);
            let velocity = world.water_flow_corner(tile);
            data.extend_from_slice(&velocity.x.to_le_bytes());
            data.extend_from_slice(&velocity.y.to_le_bytes());
            let wet = world.get_tile(tile) == Some(TileType::Water);
            data.extend_from_slice(&(if wet { 1.0_f32 } else { 0.0 }).to_le_bytes());
            let tone = if wet {
                let floor = MIN_ELEVATION as f32;
                let elevation = world.get_elevation(tile).unwrap_or(0) as f32;
                let height = ((elevation - floor) / (-2.0 * floor)).clamp(0.0, 1.0);
                let brightness = 0.55 + height * 0.45;
                // Magnitude stores brightness, sign distinguishes painted water.
                if world.has_painted_water(tile) {
                    -brightness
                } else {
                    brightness
                }
            } else {
                0.0
            };
            data.extend_from_slice(&tone.to_le_bytes());
        }
    }
    data
}

pub(super) fn create_chunk_water_material(
    world: &PhysicalWorld,
    chunk: IVec2,
    mode: TileRenderingMode,
    template: &MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    materials: &mut Assets<BasicTileMapOverlayMaterial>,
    images: &mut Assets<Image>,
) -> MaterialTilemapHandle<BasicTileMapOverlayMaterial> {
    let mut material = materials.get(&template.0).cloned().unwrap_or_default();
    let mut image = Image::new(
        Extent3d {
            width: FLOW_TEXTURE_SIZE,
            height: FLOW_TEXTURE_SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        flow_texture_data(world, chunk),
        TextureFormat::Rgba32Float,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    material.water_flow = images.add(image);
    material.water.enabled = 1;
    if world.is_ocean_canvas() {
        // The editor canvas is deep water everywhere, with minimal seabed showing through.
        material.water.opacity = 0.9;
    }
    material.water.flow_origin = (chunk * CHUNK_SIZE as i32).as_vec2();
    material.water.vertical_scale = mode.vertical_scale();
    MaterialTilemapHandle::from(materials.add(material))
}

/// Terrain/water edits refresh the visible flow textures. Streaming chunks
/// builds their texture directly, so the entire finite world stays on the CPU.
pub(super) fn refresh_water_flow_textures(
    world: Res<PhysicalWorld>,
    mut revision: Local<Option<u64>>,
    maps: Query<(
        &WaterFlowMap,
        &MaterialTilemapHandle<BasicTileMapOverlayMaterial>,
    )>,
    materials: Res<Assets<BasicTileMapOverlayMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if *revision == Some(world.water_flow_revision()) {
        return;
    }
    for (map, handle) in &maps {
        if let Some(material) = materials.get(&handle.0)
            && let Some(mut image) = images.get_mut(&material.water_flow)
        {
            image.data = Some(flow_texture_data(&world, map.0));
        }
    }
    *revision = Some(world.water_flow_revision());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{BiomeType, CHUNK_SIZE_USIZE, Chunk, TileType};

    #[test]
    fn flow_textures_share_the_halo_and_follow_live_terrain_edits() {
        let mut world = PhysicalWorld::default();
        for cx in -1..=0 {
            let mut chunk = Chunk {
                elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                tiles: [[TileType::Water; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                biome: [[BiomeType::Ocean; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
            };
            for y in 0..CHUNK_SIZE_USIZE {
                for x in 0..CHUNK_SIZE_USIZE {
                    chunk.elevation[y][x] = -(cx * CHUNK_SIZE as i32 + x as i32);
                }
            }
            world.insert_chunk(IVec2::new(cx, 0), chunk);
        }
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<BasicTileMapOverlayMaterial>>()
            .insert_resource(world)
            .add_systems(Update, refresh_water_flow_textures);
        let mut handles = Vec::new();
        app.world_mut()
            .resource_scope(|world, mut images: Mut<Assets<Image>>| {
                world.resource_scope(
                    |world, mut materials: Mut<Assets<BasicTileMapOverlayMaterial>>| {
                        for cx in -1..=0 {
                            let chunk = IVec2::new(cx, 0);
                            let handle = create_chunk_water_material(
                                world.resource::<PhysicalWorld>(),
                                chunk,
                                TileRenderingMode::Perspective,
                                &MaterialTilemapHandle::default(),
                                &mut materials,
                                &mut images,
                            );
                            handles.push(handle.clone());
                            world.spawn((WaterFlowMap(chunk), handle));
                        }
                    },
                );
            });
        app.update();
        let textures: Vec<_> = handles
            .iter()
            .map(|handle| {
                app.world()
                    .resource::<Assets<BasicTileMapOverlayMaterial>>()
                    .get(&handle.0)
                    .unwrap()
                    .water_flow
                    .clone()
            })
            .collect();
        let images = app.world().resource::<Assets<Image>>();
        let left = images.get(&textures[0]).unwrap();
        let right = images.get(&textures[1]).unwrap();
        assert_eq!(left.texture_descriptor.format, TextureFormat::Rgba32Float);
        for y in 0..FLOW_TEXTURE_SIZE as usize {
            for halo in 0..2 {
                let l = (y * FLOW_TEXTURE_SIZE as usize + CHUNK_SIZE as usize + halo) * 16;
                let r = (y * FLOW_TEXTURE_SIZE as usize + halo) * 16;
                assert_eq!(
                    &left.data.as_ref().unwrap()[l..l + 16],
                    &right.data.as_ref().unwrap()[r..r + 16]
                );
            }
        }
        let water_mask_at = |image: &Image, x: usize, y: usize| {
            let offset = (y * FLOW_TEXTURE_SIZE as usize + x) * 16 + 8;
            f32::from_le_bytes(
                image.data.as_ref().unwrap()[offset..offset + 4]
                    .try_into()
                    .unwrap(),
            )
        };
        // The shared chunk edge is open water, so it must not become a foam rim.
        assert_eq!(water_mask_at(left, CHUNK_SIZE as usize, 3), 1.0);
        assert_eq!(water_mask_at(right, 0, 3), 1.0);
        let brightness = |x| {
            let offset = (3 * FLOW_TEXTURE_SIZE as usize + x) * 16 + 12;
            f32::from_le_bytes(
                right.data.as_ref().unwrap()[offset..offset + 4]
                    .try_into()
                    .unwrap(),
            )
        };
        assert!(brightness(7_usize) < brightness(0_usize));
        let before = right.data.clone();
        for tile in [IVec2::ZERO, IVec2::X, IVec2::Y, IVec2::ONE] {
            app.world_mut()
                .resource_mut::<PhysicalWorld>()
                .set_tile(tile, TileType::Stone);
        }
        app.update();
        assert_ne!(
            app.world()
                .resource::<Assets<Image>>()
                .get(&textures[1])
                .unwrap()
                .data,
            before
        );
        let updated = app
            .world()
            .resource::<Assets<Image>>()
            .get(&textures[1])
            .unwrap();
        assert_eq!(water_mask_at(updated, 0, 0), 0.0);
        assert_eq!(water_mask_at(updated, 2, 2), 1.0);
        let material = app
            .world()
            .resource::<Assets<BasicTileMapOverlayMaterial>>()
            .get(&handles[1].0)
            .unwrap();
        assert_eq!(material.water.vertical_scale, 0.75);
    }

    #[test]
    fn water_shader_passes_wgsl_composition_and_validation() {
        use bevy::{
            render::render_resource::{DownlevelFlags, WgpuFeatures},
            shader::{Shader, ShaderCache},
        };
        // Supply the engine entry-point interface while validating the actual
        // material source, including texture reads and all flow/noise functions.
        let interface = r#"
            struct MeshVertexOutput { @builtin(position) position: vec4<f32>, };
            struct TestView { world_from_clip: mat4x4<f32>, viewport: vec4<f32>, };
            struct TestGlobals { time: f32, };
            @group(0) @binding(0) var<uniform> view: TestView;
            @group(0) @binding(1) var<uniform> globals: TestGlobals;
            fn process_fragment(input: MeshVertexOutput) -> vec4<f32> { return vec4<f32>(1.0); }
        "#;
        let body = include_str!("../../assets/shaders/tile_map_overlay.wgsl")
            .lines()
            .filter(|line| !line.starts_with("#import"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut shaders = Assets::<Shader>::default();
        let handle = shaders.add(Shader::from_wgsl(
            format!("{interface}\n{body}"),
            "water.wgsl",
        ));
        let mut cache = ShaderCache::<(), ()>::new(
            (),
            WgpuFeatures::empty(),
            DownlevelFlags::all(),
            |_, _, _| Ok(()),
        );
        cache.set_shader(handle.id(), shaders.get(&handle).unwrap().clone());
        cache
            .get(0, handle.id(), &[])
            .expect("the water material must validate as WGSL");
    }
}
