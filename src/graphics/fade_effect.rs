use bevy::prelude::*;
use crate::player::Player;

#[derive(Component)]
pub struct Sight {
    pub distance: f32, 
}

#[derive(Component)]
pub struct FadeNearPlayer;

pub fn fade_sprites_near_player_system(
    player_query: Query<(&Transform, &Sight), With<Player>>,
    mut sprite_query: Query<(&mut Sprite, &Transform), With<FadeNearPlayer>>,
    images: Res<Assets<Image>>,
) {
    // Note: Used .get_single() here so it properly returns a Result to match with Ok()
    let Ok((player_transform, sight)) = player_query.single() else {
        info!("No player found (or multiple players)!");
        return; 
    };
    let player_pos = player_transform.translation.truncate(); 

    for (mut sprite, sprite_transform) in sprite_query.iter_mut() {
        let sprite_pos = sprite_transform.translation.truncate();

        let base_size = if let Some(custom_size) = sprite.custom_size {
            custom_size
        } else if let Some(image) = images.get(&sprite.image) {
            Vec2::new(
                image.texture_descriptor.size.width as f32,
                image.texture_descriptor.size.height as f32,
            )
        } else {
            continue; 
        };

        let extent = base_size * sprite_transform.scale.truncate();

        let position = vec2(sprite_pos.x, sprite_pos.y + (extent.y / 2.0));

        let distance = player_pos.distance(position);

        if distance < (sight.distance * 16.) {
            // 1. Get the linear value (0.0 to 1.0)
            let t = distance / (sight.distance * 16.);
            
            // 2. Apply Smoothstep: 3t^2 - 2t^3
            // This curves the interpolation for a much softer entry and exit
            let smooth_t = t * t * (3.0 - 2.0 * t);
            
            // 3. Apply your minimum alpha clamp
            let alpha = smooth_t.max(0.6);
            
            sprite.color.set_alpha(alpha);
        } else {
            sprite.color.set_alpha(1.0);
        }
    }
}
