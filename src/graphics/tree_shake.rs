use bevy::prelude::*;

use crate::{
    graphics::sway::GrassSwayMaterial,
    inventory::{AttackEvent, ItemStack, ItemType},
    sound::PlaySound,
    world_generation::FoliageType,
};

const SHAKE_DURATION: f32 = 0.45;
const SHAKE_AMPLITUDE: f32 = 0.08;
const SHAKE_FREQUENCY: f32 = 42.0;

#[derive(Component)]
pub struct TreeShake {
    elapsed: f32,
    direction: f32,
}

pub fn shake_trees_on_sword_hit(
    mut commands: Commands,
    mut attacks: MessageReader<AttackEvent>,
    items: Query<&ItemStack>,
    trees: Query<(Entity, &Transform, &FoliageType), With<MeshMaterial2d<GrassSwayMaterial>>>,
    mut sounds: MessageWriter<PlaySound>,
) {
    for attack in attacks.read() {
        if !items
            .get(attack.item_entity)
            .is_ok_and(|item| item.kind == ItemType::Sword)
        {
            continue;
        }

        for (entity, transform, kind) in &trees {
            if !matches!(
                kind,
                FoliageType::OakTree | FoliageType::BirchTree | FoliageType::SpruceTree
            ) {
                continue;
            }
            let to_tree = transform.translation.xy() - attack.origin;
            if to_tree.length_squared() > attack.range * attack.range
                || to_tree.normalize_or_zero().dot(attack.direction) <= 0.25
            {
                continue;
            }

            // Repeated strikes restart the wobble. Only the tree's private sway
            // material moves; the trunk, shadow, depth, and world data stay put.
            commands.entity(entity).insert(TreeShake {
                elapsed: 0.0,
                direction: if attack.direction.x < 0.0 { -1.0 } else { 1.0 },
            });
            sounds.write(PlaySound::spatial("tree_rustle", transform.translation.xy(), 0.45));
        }
    }
}

pub fn animate_tree_shakes(
    mut commands: Commands,
    time: Res<Time>,
    mut trees: Query<(Entity, &MeshMaterial2d<GrassSwayMaterial>, &mut TreeShake)>,
    mut materials: ResMut<Assets<GrassSwayMaterial>>,
) {
    for (entity, handle, mut shake) in &mut trees {
        shake.elapsed += time.delta_secs();
        let progress = (shake.elapsed / SHAKE_DURATION).clamp(0.0, 1.0);
        if let Some(mut material) = materials.get_mut(&handle.0) {
            material.hit_bend = shake.direction
                * SHAKE_AMPLITUDE
                * (1.0 - progress).powi(2)
                * (shake.elapsed * SHAKE_FREQUENCY).cos();
        }
        if progress >= 1.0 {
            commands.entity(entity).remove::<TreeShake>();
        }
    }
}
