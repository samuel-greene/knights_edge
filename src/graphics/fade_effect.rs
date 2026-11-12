use crate::{graphics::sway::GrassSwayMaterial, player::Player};
use bevy::prelude::*;

const MIN_OCCLUSION_ALPHA: f32 = 0.2;
const OCCLUSION_FADE_SPEED: f32 = 12.0;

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
    1.0 - (1.0 - MIN_OCCLUSION_ALPHA) * horizontal_coverage * vertical_coverage
}

fn smooth_occlusion_alpha(current: f32, target: f32, delta_secs: f32) -> f32 {
    // Ease across footprint boundaries rather than instantly applying their
    // target alpha, especially at the top where coverage changes most sharply.
    let alpha = target + (current - target) * (-OCCLUSION_FADE_SPEED * delta_secs).exp();
    if (alpha - target).abs() < 0.001 {
        target
    } else {
        alpha
    }
}

pub fn fade_sprites_near_player_system(
    time: Res<Time>,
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
        let target_alpha = occlusion_alpha(player_pos, transform.translation.truncate(), fade.size);
        let alpha = smooth_occlusion_alpha(sprite.color.alpha(), target_alpha, time.delta_secs());
        sprite.color.set_alpha(alpha);
    }

    // Foliage uses Mesh2d and GrassSwayMaterial rather than Sprite, so its opacity
    // must be applied through the material's per-entity alpha parameter.
    for (transform, material_handle, fade) in &mesh_query {
        if let Some(mut material) = sway_materials.get_mut(&material_handle.0) {
            let target_alpha =
                occlusion_alpha(player_pos, transform.translation.truncate(), fade.size);
            material.params.w =
                smooth_occlusion_alpha(material.params.w, target_alpha, time.delta_secs());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exiting_the_top_blends_back_to_opaque() {
        let size = Vec2::new(48.0, 80.0);
        let current = occlusion_alpha(Vec2::new(0.0, 80.0), Vec2::ZERO, size);
        let target = occlusion_alpha(Vec2::new(0.0, 80.01), Vec2::ZERO, size);
        assert_eq!(target, 1.0);

        let next = smooth_occlusion_alpha(current, target, 1.0 / 60.0);
        assert!(next > current && next < 0.5);
        assert!(smooth_occlusion_alpha(next, target, 1.0) > 0.99);
    }

    #[test]
    fn fade_timing_is_independent_of_frame_rate() {
        let mut at_30_fps = MIN_OCCLUSION_ALPHA;
        let mut at_120_fps = MIN_OCCLUSION_ALPHA;
        for _ in 0..15 {
            at_30_fps = smooth_occlusion_alpha(at_30_fps, 1.0, 1.0 / 30.0);
        }
        for _ in 0..60 {
            at_120_fps = smooth_occlusion_alpha(at_120_fps, 1.0, 1.0 / 120.0);
        }
        assert!((at_30_fps - at_120_fps).abs() < 0.001);
        assert!(at_30_fps > 0.99);
    }
}
