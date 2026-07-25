use bevy::prelude::*;
use rand::seq::IndexedRandom;
use std::fs;
use std::path::Path;

fn asset_folder_for_type(file_type: &str) -> Option<&'static str> {
    match file_type.to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tga" => Some("textures"),
        "wav" | "mp3" | "ogg" | "flac"                  => Some("sounds"),
        _ => None,
    }
}

pub fn load_random_from_asset_dir(
    dir_path: &str,
    file_type: &str,
) -> Option<String> {          // just return the path, no asset_server needed
    let folder = asset_folder_for_type(file_type).or_else(|| {
        warn!("load_random_from_asset_dir: unrecognized file type '{}'", file_type);
        None
    })?;

    let dir = format!("assets/{}/{}", folder, dir_path);
    let dir_as_path = Path::new(&dir);

    if dir_as_path.is_dir() {
        let matching_files: Vec<_> = fs::read_dir(dir_as_path)
            .ok()?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case(file_type))
                    .unwrap_or(false)
            })
            .collect();

        let chosen = matching_files.choose(&mut rand::rng())?;
        let asset_path = chosen.strip_prefix("assets/").ok()?;
        Some(asset_path.to_string_lossy().to_string())
    } else {
        let fallback = format!("{}/{}.{}", folder, dir_path, file_type);
        if Path::new(&format!("assets/{}", fallback)).exists() {
            Some(fallback)
        } else {
            warn!("load_random_from_asset_dir: nothing found for '{}' in '{}'", dir_path, folder);
            None
        }
    }
}