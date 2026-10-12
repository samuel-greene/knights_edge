use bevy::prelude::*;

use crate::assets::load_random_from_asset_dir;

#[derive(Component)]
pub struct Shadow(pub Vec2);

/// Makes a shadow independent of its owner's transform (for example, a bobbing pickup).
#[derive(Component)]
pub struct IndependentShadow;

/// Records which entity owns an independently spawned shadow.
#[derive(Component)]
pub struct ShadowFor(pub Entity);

pub fn spawn_sprites_on_shadows(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    entities: Query<(Entity, &Shadow, &Transform, Option<&IndependentShadow>), Added<Shadow>>,
) {
    let shadow_handle: Handle<Image> = {
        if let Some(path) = load_random_from_asset_dir("shadow", "png") {
            asset_server.load(path)
        } else {
            asset_server.load("unknown.png")
        }
    };

    for (entity, shadow, transform, independent) in entities {
        let shadow_transform = if independent.is_some() {
            Transform::from_xyz(
                transform.translation.x + shadow.0.x,
                transform.translation.y + shadow.0.y,
                transform.translation.z - 0.1,
            )
        } else {
            Transform::from_xyz(shadow.0.x, shadow.0.y, -0.1)
        };
        let shadow_entity = commands
            .spawn((
                Sprite {
                    image: shadow_handle.clone(),
                    color: Color::linear_rgba(1.0, 1.0, 1.0, 0.5),
                    ..Default::default()
                },
                shadow_transform,
            ))
            .id();
        if independent.is_some() {
            commands.entity(shadow_entity).insert(ShadowFor(entity));
        } else {
            commands.entity(entity).add_child(shadow_entity);
        }
    }
}
