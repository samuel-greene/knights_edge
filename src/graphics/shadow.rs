use bevy::prelude::*;

use crate::assets::load_random_from_asset_dir;

#[derive(Component)]
pub struct Shadow(pub Vec2);

pub fn spawn_sprites_on_shadows(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    entities: Query<(Entity, &Shadow), Added<Shadow>>,
) {
    let shadow_handle: Handle<Image> = {
        if let Some(path) = load_random_from_asset_dir("shadow", "png") {
            asset_server.load(path)
        } else {
            asset_server.load("unknown.png")
        }
    };

    for (entity, shadow) in entities {
        let shadow_entity = commands
            .spawn((
                Sprite {
                    image: shadow_handle.clone(),
                    color: Color::linear_rgba(1.0, 1.0, 1.0, 0.5),
                    ..Default::default()
                },
                Transform::from_xyz(shadow.0.x, shadow.0.y, -0.1),
            ))
            .id();
        commands.entity(entity).add_child(shadow_entity);
    }
}
