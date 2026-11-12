use bevy::{
    asset::RenderAssetUsages,
    mesh::Indices,
    prelude::*,
    render::render_resource::{AsBindGroup, PrimitiveTopology},
    shader::ShaderRef,
    sprite_render::{AlphaMode2d, Material2d},
};

use crate::{player::Player, world_generation::{PhysicalWorld, TileType}, world_rendering::TILE_SIZE};

/// A mirrored, lightly distorted copy of a sprite rendered over water.
#[derive(Component)]
pub struct WaterReflection;

#[derive(Component)]
pub struct PlayerWaterReflections {
    pub mesh: Handle<Mesh>,
    pub tiles: Vec<IVec2>,
    pub entities: Vec<Entity>,
}

pub struct ReflectionSegment {
    pub tile: IVec2,
    pub center: Vec2,
    pub size: Vec2,
    /// Portion of the original, unmirrored sprite shown in this water tile.
    pub source_uv: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct WaterReflectionMaterial {
    // x: wave speed, y: wave strength, z: per-reflection phase, w: opacity.
    #[uniform(0)]
    pub params: Vec4,
    // xy: atlas origin, zw: atlas cell size. Full textures use (0, 0, 1, 1).
    #[uniform(1)]
    pub atlas: Vec4,
    #[uniform(2)]
    pub source_uv: Vec4,
    #[texture(3)]
    #[sampler(4)]
    pub texture: Handle<Image>,
}

/// Clips a reflected sprite into water-tile-sized pieces. This is what prevents a
/// reflection from bleeding onto an adjacent grass, sand, or stone tile.
pub fn water_reflection_segments(
    world: &PhysicalWorld,
    source_center: Vec2,
    waterline_y: f32,
    source_size: Vec2,
) -> Vec<ReflectionSegment> {
    let min = Vec2::new(source_center.x - source_size.x / 2.0, waterline_y - source_size.y);
    let max = Vec2::new(source_center.x + source_size.x / 2.0, waterline_y);
    let min_tile = IVec2::new((min.x / TILE_SIZE).floor() as i32, (min.y / TILE_SIZE).floor() as i32);
    let max_tile = IVec2::new(((max.x - f32::EPSILON) / TILE_SIZE).floor() as i32, ((max.y - f32::EPSILON) / TILE_SIZE).floor() as i32);
    let mut segments = Vec::new();

    for y in min_tile.y..=max_tile.y {
        for x in min_tile.x..=max_tile.x {
            let tile = IVec2::new(x, y);
            if world.get_tile(tile) != Some(TileType::Water) {
                continue;
            }
            let tile_min = tile.as_vec2() * TILE_SIZE;
            let tile_max = tile_min + Vec2::splat(TILE_SIZE);
            let clipped_min = min.max(tile_min);
            let clipped_max = max.min(tile_max);
            let size = clipped_max - clipped_min;
            if size.x <= 0.0 || size.y <= 0.0 {
                continue;
            }
            segments.push(ReflectionSegment {
                tile,
                center: (clipped_min + clipped_max) / 2.0,
                size,
                source_uv: Vec4::new(
                    (clipped_min.x - min.x) / source_size.x,
                    (clipped_min.y - min.y) / source_size.y,
                    (clipped_max.x - min.x) / source_size.x,
                    (clipped_max.y - min.y) / source_size.y,
                ),
            });
        }
    }
    segments
}

impl Material2d for WaterReflectionMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water_reflection.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

pub fn create_reflection_quad(size: Vec2) -> Mesh {
    let half = size / 2.0;
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![
        [-half.x, -half.y, 0.0],
        [half.x, -half.y, 0.0],
        [half.x, half.y, 0.0],
        [-half.x, half.y, 0.0],
    ]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![
        [0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0],
    ]);
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    mesh
}

/// The player reflection is hidden on land and follows the current animation frame.
pub fn update_player_water_reflection(
    mut commands: Commands,
    mut player: Query<(Entity, &Transform, &Sprite, &mut PlayerWaterReflections), With<Player>>,
    atlas_layouts: Res<Assets<TextureAtlasLayout>>,
    physical_world: Res<PhysicalWorld>,
    mut materials: ResMut<Assets<WaterReflectionMaterial>>,
    // Reflection pieces are children, never the Player itself, so this remains
    // disjoint from the player query's immutable Transform access.
    mut transforms: Query<&mut Transform, Without<Player>>,
    reflection_materials: Query<&MeshMaterial2d<WaterReflectionMaterial>, With<WaterReflection>>,
) {
    let Ok((player_entity, player_transform, sprite, mut player_reflections)) = player.single_mut() else {
        return;
    };
    let source_size = sprite.custom_size.unwrap_or(Vec2::new(TILE_SIZE, TILE_SIZE * 2.0));
    let segments = water_reflection_segments(
        &physical_world,
        player_transform.translation.xy(),
        player_transform.translation.y,
        source_size,
    );
    let tiles: Vec<_> = segments.iter().map(|segment| segment.tile).collect();

    if player_reflections.tiles != tiles {
        for entity in player_reflections.entities.drain(..) {
            commands.entity(entity).despawn();
        }
        player_reflections.tiles = tiles;
        for segment in &segments {
            let reflection = commands.spawn((
                WaterReflection,
                Mesh2d(player_reflections.mesh.clone()),
                MeshMaterial2d(materials.add(WaterReflectionMaterial {
                    params: Vec4::new(3.0, 0.045, 0.7, 0.32),
                    atlas: Vec4::new(0.0, 0.0, 1.0 / 8.0, 1.0 / 12.0),
                    source_uv: segment.source_uv,
                    texture: sprite.image.clone(),
                })),
                Transform::from_xyz(
                    segment.center.x - player_transform.translation.x,
                    segment.center.y - player_transform.translation.y,
                    crate::world_rendering::WATER_REFLECTION_Z,
                ).with_scale(segment.size.extend(1.0)),
            )).id();
            commands.entity(player_entity).add_child(reflection);
            player_reflections.entities.push(reflection);
        }
    }

    for (segment, entity) in segments.iter().zip(&player_reflections.entities) {
        let Ok(material_handle) = reflection_materials.get(*entity) else {
            continue;
        };
        let Some(mut material) = materials.get_mut(&material_handle.0) else {
            continue;
        };
        material.source_uv = segment.source_uv;

        if let Some(atlas) = &sprite.texture_atlas
            && let Some(layout) = atlas_layouts.get(&atlas.layout)
            && let Some(rect) = layout.textures.get(atlas.index)
        {
            let image_size = layout.size.as_vec2();
            material.atlas = Vec4::new(
                rect.min.x as f32 / image_size.x,
                rect.min.y as f32 / image_size.y,
                rect.width() as f32 / image_size.x,
                rect.height() as f32 / image_size.y,
            );
        }
        if let Ok(mut reflection_transform) = transforms.get_mut(*entity) {
            reflection_transform.translation = Vec3::new(
                segment.center.x - player_transform.translation.x,
                segment.center.y - player_transform.translation.y,
                crate::world_rendering::WATER_REFLECTION_Z,
            );
            reflection_transform.scale = segment.size.extend(1.0);
        }
    }
}
