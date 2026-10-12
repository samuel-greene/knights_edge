use crate::{graphics::sway::GrassSwayMaterial, player::Player};
use bevy::prelude::*;

#[derive(Component)]
pub struct Sight {
    pub distance: f32,
}

#[derive(Component)]
pub struct FadeNearPlayer {
    /// Rendered width and height for an object whose transform is its bottom center.
    pub size: Vec2,
}

impl FadeNearPlayer {
    pub fn bottom_center(size: Vec2) -> Self {
        Self { size }
    }
}

fn occlusion_alpha(player_pos: Vec2, object_bottom_center: Vec2, size: Vec2) -> f32 {
    let local_pos = player_pos - object_bottom_center;
    let half_width = size.x / 2.0;

    // A bottom-centered object covers x: [-width/2, width/2] and y: [0, height].
    // Positions outside this footprint are not visually occluded and must stay opaque.
    if local_pos.x.abs() > half_width || local_pos.y < 0.0 || local_pos.y > size.y {
        return 1.0;
    }

    // Trees obscure the player most through their canopy, not at the trunk. Increase
    // the fade as the player moves from the base toward the top of the sprite.
    let horizontal_coverage = 1.0 - (local_pos.x.abs() / half_width);
    let vertical_coverage = local_pos.y / size.y;
    1.0 - 0.4 * horizontal_coverage * vertical_coverage
}

pub fn fade_sprites_near_player_system(
    player_query: Query<&Transform, With<Player>>,
    mut sprite_query: Query<(&mut Sprite, &Transform, &FadeNearPlayer)>,
    mesh_query: Query<(
        &Transform,
        &MeshMaterial2d<GrassSwayMaterial>,
        &FadeNearPlayer,
    )>,
    mut sway_materials: ResMut<Assets<GrassSwayMaterial>>,
) {
    let Ok(player_transform) = player_query.single() else {
        info!("No player found (or multiple players)!");
        return;
    };
    let player_pos = player_transform.translation.truncate();

    for (mut sprite, transform, fade) in sprite_query.iter_mut() {
        sprite.color.set_alpha(occlusion_alpha(
            player_pos,
            transform.translation.truncate(),
            fade.size,
        ));
    }

    // Foliage uses Mesh2d and GrassSwayMaterial rather than Sprite, so its opacity
    // must be applied through the material's per-entity alpha parameter.
    for (transform, material_handle, fade) in &mesh_query {
        if let Some(mut material) = sway_materials.get_mut(&material_handle.0) {
            material.params.w =
                occlusion_alpha(player_pos, transform.translation.truncate(), fade.size);
        }
    }
}
