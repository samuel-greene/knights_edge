use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};
use crate::{world_control::TILE_SIZE, world_generation::{CHUNK_SIZE, FoliageType, PhysicalWorld, TileType, Chunk}};

const MINIMAP_SIZE: u32 = 256;     // Minimap texture resolution (256x256 pixels)
const TILES_PER_PIXEL: i32 = 2;    // Scale factor: 1 = 256 tiles, 2 = 512 tiles, 4 = 1024 tiles across

#[derive(Resource)]
pub struct MinimapData {
    pub image_handle: Handle<Image>,
}

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_minimap)
           .add_systems(Update, update_minimap_texture);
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
    commands.insert_resource(MinimapData { image_handle: image_handle.clone() });

    commands
        .spawn((
            Node {
                width: Val::Px(MINIMAP_SIZE as f32),
                height: Val::Px(MINIMAP_SIZE as f32),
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
) {
    let Ok(player_transform) = player_query.single() else { return };
    let Some(mut image) = images.get_mut(&minimap_data.image_handle) else { return };

    let data_buffer = image.data.as_mut().unwrap();

    let player_pos = player_transform.translation.truncate();
    let player_tile = (player_pos / TILE_SIZE).as_ivec2();
    let half_map = (MINIMAP_SIZE / 2) as i32;

    let mut cached_chunk_pos = IVec2::MAX;
    let mut cached_chunk: Option<&Chunk> = None;

    for py in 0..MINIMAP_SIZE as i32 {
        let tex_y = (MINIMAP_SIZE as i32 - 1) - py;
        let tile_y = player_tile.y + (py - half_map) * TILES_PER_PIXEL;

        for px in 0..MINIMAP_SIZE as i32 {
            let byte_idx = ((tex_y * MINIMAP_SIZE as i32 + px) * 4) as usize;

            // Render a 3x3 red dot for Player position
            if (px - half_map).abs() <= 1 && (py - half_map).abs() <= 1 {
                data_buffer[byte_idx..byte_idx + 4].copy_from_slice(&[255, 0, 0, 255]);
                continue;
            }

            let tile_x = player_tile.x + (px - half_map) * TILES_PER_PIXEL;
            let target_tile = IVec2::new(tile_x, tile_y);

            let chunk_pos = target_tile.div_euclid(IVec2::splat(CHUNK_SIZE as i32));
            if chunk_pos != cached_chunk_pos {
                cached_chunk_pos = chunk_pos;
                cached_chunk = physical_world.iter_chunks().get(&chunk_pos);
            }

            let mut color = [0, 0, 0, 0];

            if let Some(chunk) = cached_chunk {
                let local_x = target_tile.x.rem_euclid(CHUNK_SIZE as i32) as usize;
                let local_y = target_tile.y.rem_euclid(CHUNK_SIZE as i32) as usize;

                color = get_tile_color(chunk.tiles[local_y][local_x]);
                
                // Fetch elevation f32 and darken accordingly
                let elevation = chunk.elevation[local_y][local_x];
                if chunk.tiles[local_y][local_x] != TileType::Water {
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
}

fn apply_altitude_darkening(color: [u8; 4], elevation: f32) -> [u8; 4] {
    // Normalize 45..125 range to 0.0..1.0 (safely clamped)
    let norm_elevation = ((elevation - 45.0) / 80.0).clamp(0.0, 1.0);

    // 45.0 altitude = 100% brightness
    // 125.0 altitude = 30% brightness (70% max darkening)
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
        TileType::Dirt => [112, 72, 50, 255],
        TileType::Stone => [120, 120, 120, 255],
        TileType::Snow => [240, 250, 250, 255],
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