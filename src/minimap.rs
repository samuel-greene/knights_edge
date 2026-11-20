use crate::{
    world_control::world_to_int_tile,
    world_generation::{CHUNK_SIZE, Chunk, MAX_ELEVATION, MIN_ELEVATION, PhysicalWorld, TileType},
};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};

/// Texture resolution is separate from the UI size to bound redraw cost.
const MINIMAP_SIZE: u32 = 96;
/// 50% larger display, without increasing the number of sampled pixels.
const MINIMAP_DISPLAY_SIZE: f32 = 288.0;
/// World tiles represented by one minimap pixel. Increase to zoom out.
const TILES_PER_PIXEL: i32 = 3;
/// Minimap color at sea level, used for the shallowest water.
const SHALLOW_WATER_COLOR: [u8; 3] = [35, 128, 190];
/// Minimap color at the ocean-floor limit.
const DEEP_WATER_COLOR: [u8; 3] = [6, 30, 82];

#[derive(Resource)]
pub struct MinimapData {
    pub image_handle: Handle<Image>,
}

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_minimap).add_systems(
            Update,
            update_minimap_texture.run_if(crate::world_generation::world_is_ready),
        );
    }
}

fn setup_minimap(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let size = Extent3d {
        width: MINIMAP_SIZE,
        height: MINIMAP_SIZE,
        depth_or_array_layers: 1,
    };

    let mut image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;

    let image_handle = images.add(image);
    commands.insert_resource(MinimapData {
        image_handle: image_handle.clone(),
    });

    commands
        .spawn((
            Node {
                width: Val::Px(MINIMAP_DISPLAY_SIZE),
                height: Val::Px(MINIMAP_DISPLAY_SIZE),
                position_type: PositionType::Absolute,
                top: Val::Px(20.0),
                right: Val::Px(20.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor::all(Color::BLACK),
            BackgroundColor(Color::srgba(0., 0., 0., 0.5)),
        ))
        .with_children(|parent| {
            parent.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                ImageNode::new(image_handle),
            ));
        });
}

fn update_minimap_texture(
    player_query: Query<&Transform, With<crate::player::Player>>,
    physical_world: Res<PhysicalWorld>,
    minimap_data: Res<MinimapData>,
    mut images: ResMut<Assets<Image>>,
    mut last_sample_center: Local<Option<IVec2>>,
) {
    let Ok(player_transform) = player_query.single() else {
        return;
    };
    let player_tile = world_to_int_tile(player_transform.translation.truncate());
    let sample_center = minimap_sample_center(player_tile);
    if *last_sample_center == Some(sample_center) && !physical_world.is_changed() {
        return;
    }
    let Some(mut image) = images.get_mut(&minimap_data.image_handle) else {
        return;
    };

    let data_buffer = image.data.as_mut().unwrap();

    let half_map = (MINIMAP_SIZE / 2) as i32;

    let mut cached_chunk_pos = IVec2::MAX;
    let mut cached_chunk: Option<&Chunk> = None;

    for py in 0..MINIMAP_SIZE as i32 {
        let tex_y = (MINIMAP_SIZE as i32 - 1) - py;
        let tile_y = sample_center.y + (py - half_map) * TILES_PER_PIXEL;

        for px in 0..MINIMAP_SIZE as i32 {
            let byte_idx = ((tex_y * MINIMAP_SIZE as i32 + px) * 4) as usize;

            // Render a 3x3 red dot for Player position
            if (px - half_map).abs() <= 1 && (py - half_map).abs() <= 1 {
                data_buffer[byte_idx..byte_idx + 4].copy_from_slice(&[255, 0, 0, 255]);
                continue;
            }

            let tile_x = sample_center.x + (px - half_map) * TILES_PER_PIXEL;
            let target_tile = IVec2::new(tile_x, tile_y);

            let chunk_pos = target_tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
            if chunk_pos != cached_chunk_pos {
                cached_chunk_pos = chunk_pos;
                cached_chunk = physical_world.chunk(chunk_pos);
            }

            let mut color = [0, 0, 0, 0];

            if let Some(chunk) = cached_chunk {
                let local_x = target_tile.x.rem_euclid(CHUNK_SIZE as i32) as usize;
                let local_y = target_tile.y.rem_euclid(CHUNK_SIZE as i32) as usize;

                let elevation = chunk.elevation[local_y][local_x];
                color = get_tile_color(chunk.tiles[local_y][local_x]);
                if chunk.tiles[local_y][local_x] == TileType::Water {
                    color = get_water_depth_color(elevation);
                } else {
                    color = apply_altitude_darkening(color, elevation);
                }

                // If foliage is re-enabled later:
                // if let Some(foliage) = chunk.foliage[local_y][local_x] {
                //     color = apply_altitude_darkening(get_foliage_color(foliage), elevation);
                // }
            }

            data_buffer[byte_idx..byte_idx + 4].copy_from_slice(&color);
        }
    }
    *last_sample_center = Some(sample_center);
}

fn minimap_sample_center(player_tile: IVec2) -> IVec2 {
    // Anchor every pixel to the same world sampling grid. Moving within a
    // minimap pixel must not change which terrain tile every pixel samples.
    player_tile.div_euclid(IVec2::splat(TILES_PER_PIXEL)) * TILES_PER_PIXEL
}

fn get_water_depth_color(elevation: i32) -> [u8; 4] {
    // Sea level is a clear shoreline blue; the ocean floor is darkest.
    let depth = (elevation as f32 / MIN_ELEVATION as f32).clamp(0.0, 1.0);
    let depth = depth * depth * (3.0 - 2.0 * depth);
    [
        lerp_channel(SHALLOW_WATER_COLOR[0], DEEP_WATER_COLOR[0], depth),
        lerp_channel(SHALLOW_WATER_COLOR[1], DEEP_WATER_COLOR[1], depth),
        lerp_channel(SHALLOW_WATER_COLOR[2], DEEP_WATER_COLOR[2], depth),
        255,
    ]
}

fn lerp_channel(start: u8, end: u8, amount: f32) -> u8 {
    (start as f32 + (end as f32 - start as f32) * amount) as u8
}

fn apply_altitude_darkening(color: [u8; 4], elevation: i32) -> [u8; 4] {
    // Normalize against the same height range used by terrain generation.
    let norm_elevation = (elevation as f32 / MAX_ELEVATION as f32).clamp(0.0, 1.0);

    // Sea level = 100% brightness; the highest peaks = 30% brightness.
    let dark_factor = 1.0 - (norm_elevation * 0.7);

    [
        (color[0] as f32 * dark_factor) as u8,
        (color[1] as f32 * dark_factor) as u8,
        (color[2] as f32 * dark_factor) as u8,
        color[3],
    ]
}

fn get_tile_color(tile: TileType) -> [u8; 4] {
    match tile {
        TileType::Water => [28, 107, 160, 255],
        TileType::Sand => [212, 194, 134, 255],
        TileType::Grass => [76, 153, 68, 255],
        TileType::LushGrass => [50, 117, 43, 255],
        TileType::TundraGrass => [103, 153, 142, 255],
        TileType::DryGrass => [170, 137, 91, 255],
        TileType::Dirt => [112, 72, 50, 255],
        TileType::Stone => [120, 120, 120, 255],
        TileType::Snow => [240, 250, 250, 255],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_stay_fixed_within_each_minimap_pixel() {
        for x in -20..=20 {
            for y in -20..=20 {
                let player_tile = IVec2::new(x, y);
                let center = minimap_sample_center(player_tile);
                assert_eq!(
                    center.rem_euclid(IVec2::splat(TILES_PER_PIXEL)),
                    IVec2::ZERO
                );
                let offset = player_tile - center;
                assert!((0..TILES_PER_PIXEL).contains(&offset.x));
                assert!((0..TILES_PER_PIXEL).contains(&offset.y));
                assert_eq!(minimap_sample_center(center), center);
            }
        }
    }

    #[test]
    fn crossing_a_sample_boundary_shifts_existing_samples_one_pixel() {
        let before = minimap_sample_center(IVec2::new(TILES_PER_PIXEL - 1, 0));
        let after = minimap_sample_center(IVec2::new(TILES_PER_PIXEL, 0));
        assert_eq!(after - before, IVec2::new(TILES_PER_PIXEL, 0));
        assert_eq!(
            before + IVec2::new(7, 3) * TILES_PER_PIXEL,
            after + IVec2::new(6, 3) * TILES_PER_PIXEL,
        );
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use crate::{
        player::Player,
        world_control::tile_to_world,
        world_generation::{BiomeType, CHUNK_SIZE_USIZE},
    };

    fn minimap_app() -> App {
        let mut world = PhysicalWorld::default();
        for cy in -2..=2 {
            for cx in -2..=2 {
                let mut chunk = Chunk {
                    elevation: [[0; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[None; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                };
                for y in 0..CHUNK_SIZE_USIZE {
                    for x in 0..CHUNK_SIZE_USIZE {
                        let tile_x = cx * CHUNK_SIZE as i32 + x as i32;
                        let tile_y = cy * CHUNK_SIZE as i32 + y as i32;
                        chunk.elevation[y][x] = (tile_x + 3 * tile_y).rem_euclid(MAX_ELEVATION + 1);
                    }
                }
                world.insert_chunk(IVec2::new(cx, cy), chunk);
            }
        }

        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .insert_resource(world)
            .add_plugins(MinimapPlugin);
        app.world_mut().spawn((Player, Transform::default()));
        app
    }

    fn render_at(app: &mut App, tile: IVec2) -> Vec<u8> {
        let world = app.world_mut();
        let mut query = world.query_filtered::<&mut Transform, With<Player>>();
        query.single_mut(world).unwrap().translation = tile_to_world(tile).extend(0.0);
        app.update();
        let handle = &app.world().resource::<MinimapData>().image_handle;
        app.world()
            .resource::<Assets<Image>>()
            .get(handle)
            .unwrap()
            .data
            .clone()
            .unwrap()
    }

    #[test]
    fn terrain_samples_stay_stable_within_a_minimap_cell() {
        let mut app = minimap_app();
        for origin in [
            IVec2::ZERO,
            IVec2::splat(-TILES_PER_PIXEL),
            IVec2::new(-TILES_PER_PIXEL, 0),
            IVec2::new(0, -TILES_PER_PIXEL),
        ] {
            let baseline = render_at(&mut app, origin);
            for offset in [IVec2::X, IVec2::Y, IVec2::splat(TILES_PER_PIXEL - 1)] {
                let moved = render_at(&mut app, origin + offset);
                assert!(
                    baseline == moved,
                    "terrain samples changed at {:?}",
                    origin + offset
                );
            }
        }
    }

    #[test]
    fn crossing_a_cell_boundary_scrolls_the_terrain_one_pixel() {
        let mut app = minimap_app();
        let before = render_at(&mut app, -IVec2::X);
        let after = render_at(&mut app, IVec2::ZERO);
        assert!(before != after, "terrain did not scroll");

        let width = MINIMAP_SIZE as usize;
        let center_row = width - 1 - width / 2;
        let row_bytes = width * 4;
        for row in 0..width {
            if row.abs_diff(center_row) <= 1 {
                continue; // The player marker stays in place.
            }
            let start = row * row_bytes;
            let end = start + row_bytes;
            assert!(
                before[start + 4..end] == after[start..end - 4],
                "row {row} did not scroll by one pixel",
            );
        }
    }
}

// fn get_foliage_color(foliage: FoliageType) -> [u8; 4] {
//     match foliage {
//         FoliageType::OakTree => [30, 80, 30, 255],
//         FoliageType::SpruceTree => [20, 60, 40, 255],
//         FoliageType::BirchTree => [200, 210, 200, 255],
//         FoliageType::PinkFlower => [230, 100, 180, 255],
//         FoliageType::SmallFlowers => [240, 230, 80, 255],
//         FoliageType::SmallCactus => [100, 180, 80, 255],
//         FoliageType::TallGrass => [85, 170, 75, 255],
//         FoliageType::DeadGrass => [160, 150, 100, 255],
//         FoliageType::Stone => [80, 80, 80, 255],
//     }
// }
