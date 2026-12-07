use bevy::prelude::*;

use crate::{
    graphics::reflection::{WaterReflection, WaterReflectionMaterial, create_reflection_quad},
    world_generation::{CHUNK_SIZE, PhysicalWorld, TileType},
};

use super::{
    PAINTED_WATER_SURFACE_Z, RenderWorld, TILE_SIZE, TileRenderingMode, WATER_MASK_ATLAS,
    WATER_REFLECTION_Z, WATER_SURFACE_Z,
    tile_selection::{DUAL_GRID_OFFSETS, EMPTY_TILE_TEXTURE, dual_grid_index},
    water::WaterFlowMap,
};

#[derive(Component, Default)]
pub(super) struct FoliageReflectionSource {
    mesh: Option<(Vec2, Handle<Image>)>,
    checked: Option<(Vec2, AssetId<Image>)>,
}

impl FoliageReflectionSource {
    pub(super) fn mesh(size: Vec2, texture: Handle<Image>) -> Self {
        Self {
            mesh: Some((size, texture)),
            ..default()
        }
    }
}

pub(super) fn update_foliage_reflections(
    mut commands: Commands,
    world: Res<PhysicalWorld>,
    rendered: Res<RenderWorld>,
    mode: Res<TileRenderingMode>,
    asset_server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaterReflectionMaterial>>,
    water_maps: Query<(), Added<WaterFlowMap>>,
    mut removed_water_maps: RemovedComponents<WaterFlowMap>,
    mut foliage: Query<(
        Entity,
        &Transform,
        &mut FoliageReflectionSource,
        Option<&Sprite>,
        Option<&Children>,
    )>,
    reflections: Query<(), With<WaterReflection>>,
    mut revision: Local<Option<u64>>,
    mut assets: Local<Option<(Handle<Mesh>, Handle<Image>)>>,
) {
    let removed_maps = removed_water_maps.read().count() > 0;
    let water_changed = *revision != Some(world.water_flow_revision())
        || mode.is_changed()
        || !water_maps.is_empty()
        || removed_maps;
    *revision = Some(world.water_flow_revision());

    let projection = Vec2::new(1.0, mode.vertical_scale());
    let tile_size = projection * TILE_SIZE;
    // Dual-grid artwork sits halfway between the physical tile centers.
    let grid_offset = tile_size * 0.5;
    for (entity, transform, mut source, sprite, children) in &mut foliage {
        let image_source = match sprite {
            Some(sprite) => sprite
                .custom_size
                .or_else(|| images.get(&sprite.image).map(|image| image.size_f32()))
                .map(|size| (size, &sprite.image)),
            None => source.mesh.as_ref().map(|(size, texture)| (*size, texture)),
        };
        let checked = image_source.map(|(size, image)| (size, image.id()));
        if !water_changed && source.checked == checked {
            continue;
        }
        let image_source = image_source.map(|(size, texture)| (size, texture.clone()));
        source.checked = checked;
        for child in children.into_iter().flatten() {
            if reflections.contains(*child) {
                commands.entity(*child).despawn();
            }
        }
        let Some((size, texture)) = image_source else {
            continue;
        };

        let anchor = transform.translation.xy();
        let size = size * projection;
        let min = anchor - Vec2::new(size.x / 2.0, size.y);
        let max = anchor + Vec2::new(size.x / 2.0, 0.0);
        let first = ((min - grid_offset) / tile_size).floor().as_ivec2();
        let end = ((max - grid_offset) / tile_size).ceil().as_ivec2();
        for y in first.y..end.y {
            for x in first.x..end.x {
                let tile = IVec2::new(x, y);
                if !rendered.is_rendered(tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32))) {
                    continue;
                }
                let corners = DUAL_GRID_OFFSETS.map(|offset| tile + offset);
                let index = dual_grid_index(
                    corners.map(|corner| world.get_tile(corner)),
                    TileType::Water,
                );
                if index == EMPTY_TILE_TEXTURE {
                    continue;
                }
                let surface_z = if corners
                    .into_iter()
                    .any(|corner| world.has_painted_water(corner))
                {
                    PAINTED_WATER_SURFACE_Z
                } else {
                    WATER_SURFACE_Z
                };

                let tile_min = tile.as_vec2() * tile_size + grid_offset;
                let clip_min = min.max(tile_min);
                let clip_max = max.min(tile_min + tile_size);
                let clip_size = clip_max - clip_min;
                let uv_min = (clip_min - min) / size;
                let uv_max = (clip_max - min) / size;
                // The atlas is 4×4, with its origin at the top left of the image.
                let atlas_cell = Vec2::new((index % 4) as f32, (index / 4) as f32);
                let atlas_offset = Vec2::new(
                    (clip_min.x - tile_min.x) / tile_size.x,
                    (tile_min.y + tile_size.y - clip_max.y) / tile_size.y,
                );
                let mask_origin = (atlas_cell + atlas_offset) * TILE_SIZE;
                let mask_size = clip_size / projection;
                let depth = surface_z as f32 + WATER_REFLECTION_Z - WATER_SURFACE_Z as f32;
                let center = (clip_min + clip_max) / 2.0;
                let translation = center.extend(depth) - transform.translation;
                let (quad, mask) = assets.get_or_insert_with(|| {
                    (
                        meshes.add(create_reflection_quad(Vec2::ONE)),
                        asset_server.load(WATER_MASK_ATLAS),
                    )
                });
                commands.spawn((
                    ChildOf(entity),
                    WaterReflection,
                    Mesh2d(quad.clone()),
                    MeshMaterial2d(materials.add(WaterReflectionMaterial {
                        params: Vec4::new(2.6, 0.035, anchor.x * 0.03, 0.28),
                        atlas: Vec4::new(0.0, 0.0, 1.0, 1.0),
                        source_uv: Vec4::new(uv_min.x, uv_min.y, uv_max.x, uv_max.y),
                        texture: texture.clone(),
                        water_mask: Some(mask.clone()),
                        mask_rect: Vec4::new(
                            mask_origin.x,
                            mask_origin.y,
                            mask_size.x,
                            mask_size.y,
                        ),
                    })),
                    Transform::from_translation(translation).with_scale(clip_size.extend(1.0)),
                ));
            }
        }
    }
}
