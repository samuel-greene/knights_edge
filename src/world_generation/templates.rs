use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Component, Path},
};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{BiomeType, CHUNK_SIZE, FoliageType, PhysicalWorld, TileType, WorldGenerationMode};
use crate::noise::white_noise_2d;

pub const TEMPLATE_PATH: &str = "assets/configs/world_templates.json";
pub const TEMPLATE_RADIUS: i32 = 12;
pub const REGION_SIZE: i32 = 64;
const SPAWN_CLEARANCE: i32 = 8;
const CANDIDATES_PER_REGION: i32 = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateCell {
    pub ground: Option<TileType>,
    pub prop: Option<TemplateProp>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub water: bool,
}

impl TemplateCell {
    pub fn is_empty(&self) -> bool {
        !self.affects_prop() && !self.water
    }

    pub fn affects_prop(&self) -> bool {
        self.ground.is_some() || self.prop.is_some()
    }

    pub fn surface(&self) -> Option<TileType> {
        if self.water {
            Some(TileType::Water)
        } else {
            self.ground
        }
    }

    pub fn foliage(&self) -> Option<FoliageType> {
        match self.prop.as_ref() {
            Some(TemplateProp::Foliage(kind)) => Some(*kind),
            _ => None,
        }
    }

    pub fn sprite(&self) -> Option<&str> {
        self.prop.as_ref().and_then(TemplateProp::sprite)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateProp {
    Clear,
    Foliage(FoliageType),
    Sprite(String),
    SubmergedSprite(String),
}

impl TemplateProp {
    pub fn sprite(&self) -> Option<&str> {
        match self {
            Self::Sprite(path) | Self::SubmergedSprite(path) => Some(path),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateTile {
    pub offset: [i32; 2],
    #[serde(flatten)]
    pub cell: TemplateCell,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldTemplate {
    pub name: String,
    pub biome: Option<BiomeType>,
    pub chance_percent: u8,
    pub tiles: Vec<TemplateTile>,
}

impl WorldTemplate {
    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.tiles.is_empty() {
            return Err("Give the template a name and paint at least one tile.".into());
        }
        if self.chance_percent > 100 {
            return Err("Spawn chance must be between 0 and 100.".into());
        }
        if matches!(self.biome, Some(BiomeType::Ocean | BiomeType::River)) {
            return Err("Choose a land biome.".into());
        }
        let mut offsets = HashSet::new();
        for tile in &self.tiles {
            if tile
                .offset
                .iter()
                .any(|axis| !(-TEMPLATE_RADIUS..=TEMPLATE_RADIUS).contains(axis))
                || !offsets.insert(tile.offset)
                || tile.cell.is_empty()
                || tile.cell.ground == Some(TileType::Water)
            {
                return Err(
                    "Template tiles must be distinct edits within 12 tiles of the origin.".into(),
                );
            }
            if let Some(path) = tile.cell.sprite() {
                validate_sprite_path(path)?;
            }
        }
        Ok(())
    }

    fn can_generate_at(&self, world: &PhysicalWorld, origin: IVec2) -> bool {
        let mut min_height = i32::MAX;
        let mut max_height = i32::MIN;
        for tile in &self.tiles {
            let pos = origin + IVec2::from_array(tile.offset);
            if pos.abs().max_element() <= SPAWN_CLEARANCE
                || world.has_template_at(pos)
                || !matches!(world.get_tile(pos), Some(kind) if kind != TileType::Water)
                || self
                    .biome
                    .is_some_and(|biome| world.get_biome(pos) != Some(biome))
            {
                return false;
            }
            let Some(height) = world.get_elevation(pos) else {
                return false;
            };
            min_height = min_height.min(height);
            max_height = max_height.max(height);
            if max_height.abs_diff(min_height) > 1 {
                return false;
            }
        }
        true
    }
}

fn validate_sprite_path(path: &str) -> Result<(), String> {
    let asset_path = Path::new(path);
    if path.contains(['#', ':', '\\'])
        || asset_path.extension().and_then(|ext| ext.to_str()) != Some("png")
        || !asset_path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err("Use a PNG path relative to assets/, such as textures/my_prop.png.".into());
    }
    Ok(())
}

pub fn check_sprite_file(path: &str) -> Result<(), String> {
    validate_sprite_path(path)?;
    if !Path::new("assets").join(path).is_file() {
        return Err(format!("PNG not found in assets/: {path}"));
    }
    Ok(())
}

#[derive(Resource, Default)]
pub struct WorldTemplates {
    pub saved: Vec<WorldTemplate>,
    pub load_error: Option<String>,
}

impl WorldTemplates {
    pub fn load() -> Self {
        match Self::read(Path::new(TEMPLATE_PATH)) {
            Ok(saved) => Self {
                saved,
                load_error: None,
            },
            Err(error) => {
                let message = format!("Could not load {TEMPLATE_PATH}: {error}");
                warn!("{message}");
                Self {
                    saved: Vec::new(),
                    load_error: Some(message),
                }
            }
        }
    }

    fn read(path: &Path) -> Result<Vec<WorldTemplate>, String> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let mut saved: Vec<WorldTemplate> =
            serde_json::from_slice(&data).map_err(|error| error.to_string())?;
        for template in &saved {
            template
                .validate()
                .map_err(|error| format!("{}: {error}", template.name))?;
        }
        saved.sort_by(|a, b| a.name.cmp(&b.name));
        if saved.windows(2).any(|pair| pair[0].name == pair[1].name) {
            return Err("Template names must be unique.".into());
        }
        Ok(saved)
    }

    pub fn save(
        &mut self,
        mut draft: WorldTemplate,
        previous_name: Option<&str>,
    ) -> Result<String, String> {
        if let Some(error) = &self.load_error {
            return Err(error.clone());
        }
        draft.name = draft.name.trim().to_owned();
        draft.validate()?;
        for path in draft
            .tiles
            .iter()
            .filter_map(|tile| tile.cell.sprite())
            .collect::<HashSet<_>>()
        {
            check_sprite_file(path)?;
        }
        if previous_name != Some(draft.name.as_str())
            && self.saved.iter().any(|saved| saved.name == draft.name)
        {
            return Err("A template already has that name.".into());
        }
        let name = draft.name.clone();
        draft.tiles.sort_by_key(|tile| tile.offset);
        let mut saved = self.saved.clone();
        saved.retain(|template| Some(template.name.as_str()) != previous_name);
        saved.push(draft);
        saved.sort_by(|a, b| a.name.cmp(&b.name));
        let data = serde_json::to_vec_pretty(&saved).map_err(|error| error.to_string())?;
        write_catalog(Path::new(TEMPLATE_PATH), &data)
            .map_err(|error| format!("Save failed: {error}"))?;
        self.saved = saved;
        Ok(name)
    }

    pub(super) fn place_region(
        &self,
        world: &mut PhysicalWorld,
        mode: WorldGenerationMode,
        seed: i32,
        region_index: usize,
    ) -> bool {
        let side = (mode.chunks_per_axis() * CHUNK_SIZE as i32 / REGION_SIZE) as usize;
        if region_index >= side * side
            || self
                .saved
                .iter()
                .all(|template| template.chance_percent == 0)
        {
            return false;
        }
        let region = IVec2::new((region_index % side) as i32, (region_index / side) as i32);
        let region_origin =
            region * REGION_SIZE + IVec2::splat(mode.minimum_chunk() * CHUNK_SIZE as i32);
        for template in self
            .saved
            .iter()
            .filter(|template| template.chance_percent > 0)
        {
            // Stable across launches and independent of the order in which templates were saved.
            let salt = template.name.bytes().fold(seed, |hash, byte| {
                (hash ^ i32::from(byte)).wrapping_mul(16_777_619)
            });
            let x = region.x.wrapping_add(salt);
            let y = region.y.wrapping_sub(salt);
            if template.chance_percent < 100
                && white_noise_2d(x, y) * 100.0 >= f32::from(template.chance_percent)
            {
                continue;
            }
            for attempt in 0..CANDIDATES_PER_REGION {
                let sample = |dx, dy| {
                    (white_noise_2d(x.wrapping_add(dx), y.wrapping_add(dy)) * REGION_SIZE as f32)
                        as i32
                        % REGION_SIZE
                };
                let origin = region_origin
                    + IVec2::new(
                        sample(1009 + attempt * 13, 2027),
                        sample(3001, 4001 + attempt * 17),
                    );
                if template.can_generate_at(world, origin) {
                    world.place_template(origin, &template.tiles);
                    break;
                }
            }
        }
        true
    }
}

fn write_catalog(path: &Path, data: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_generation::{CHUNK_SIZE_USIZE, Chunk};

    fn flat_world() -> PhysicalWorld {
        let mode = WorldGenerationMode::Debug;
        let mut world = PhysicalWorld::default();
        for index in 0..(mode.chunks_per_axis() as usize).pow(2) {
            world.insert_chunk(
                mode.chunk_position(index),
                Chunk {
                    elevation: [[4; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    tiles: [[TileType::Grass; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    foliage: [[Some(FoliageType::TallGrass); CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                    biome: [[BiomeType::Plains; CHUNK_SIZE_USIZE]; CHUNK_SIZE_USIZE],
                },
            );
        }
        world
    }

    fn clearing() -> WorldTemplate {
        WorldTemplate {
            name: "Trail marker".into(),
            biome: Some(BiomeType::Plains),
            chance_percent: 100,
            tiles: vec![
                TemplateTile {
                    offset: [0, 0],
                    cell: TemplateCell {
                        ground: Some(TileType::Dirt),
                        prop: Some(TemplateProp::Sprite("textures/trail_marker.png".into())),
                        water: false,
                    },
                },
                TemplateTile {
                    offset: [1, 0],
                    cell: TemplateCell {
                        ground: Some(TileType::Stone),
                        prop: None,
                        water: false,
                    },
                },
            ],
        }
    }

    #[test]
    fn cross_chunk_placement_claims_the_full_footprint_and_rejects_invalid_ground() {
        let origin = IVec2::new(-25, -20);
        let neighbor = origin + IVec2::X;
        let mut world = flat_world();
        let template = clearing();
        assert!(template.can_generate_at(&world, origin));
        assert!(!template.can_generate_at(&world, IVec2::ZERO));
        world.set_tile(neighbor, TileType::Water);
        assert!(!template.can_generate_at(&world, origin));
        world.set_tile(neighbor, TileType::Grass);
        world.set_biome(neighbor, BiomeType::Forest);
        assert!(!template.can_generate_at(&world, origin));
        world.set_biome(neighbor, BiomeType::Plains);
        world.place_template(origin, &template.tiles);

        assert_eq!(world.get_tile(origin), Some(TileType::Dirt));
        assert_eq!(world.get_tile(neighbor), Some(TileType::Stone));
        assert_eq!(
            world.get_template_sprite(origin),
            Some("textures/trail_marker.png")
        );
        assert_eq!(world.get_foliage(neighbor), None);
        assert!(world.has_template_at(origin) && world.has_template_at(neighbor));
        assert!(!template.can_generate_at(&world, origin - IVec2::X));
    }

    #[test]
    fn painted_water_templates_keep_the_bed_and_props_after_generation() {
        let origin = IVec2::new(-25, -20);
        let mut world = flat_world();
        let sprite = TemplateProp::SubmergedSprite("textures/trail_marker.png".into());
        let mut template = clearing();
        template.tiles[0].cell = TemplateCell {
            ground: Some(TileType::Stone),
            prop: Some(sprite.clone()),
            water: true,
        };
        template.tiles[1].cell = TemplateCell {
            water: true,
            ..default()
        };
        let serialized = serde_json::to_vec(&template).unwrap();
        let loaded = serde_json::from_slice::<WorldTemplate>(&serialized).unwrap();
        loaded.validate().unwrap();
        assert_eq!(loaded, template);
        assert!(loaded.can_generate_at(&world, origin));
        world.place_template(origin, &loaded.tiles);

        assert_eq!(world.get_tile(origin), Some(TileType::Water));
        assert_eq!(world.get_ground_tile(origin), Some(TileType::Stone));
        assert_eq!(world.template_prop(origin), Some(&sprite));
        let neighbor = origin + IVec2::X;
        assert_eq!(world.get_tile(neighbor), Some(TileType::Water));
        assert_eq!(world.get_ground_tile(neighbor), Some(TileType::Grass));
        assert_eq!(world.get_foliage(neighbor), Some(FoliageType::TallGrass));
        assert!(world.has_painted_water(origin) && world.has_painted_water(neighbor));
    }

    #[test]
    fn saved_templates_generate_repeatable_footprints_and_zero_chance_is_inert() {
        let template = clearing();
        let serialized = serde_json::to_vec(&template).unwrap();
        assert!(!String::from_utf8_lossy(&serialized).contains("\"water\""));
        assert_eq!(
            serde_json::from_slice::<WorldTemplate>(&serialized).unwrap(),
            template
        );

        let mut disabled = template.clone();
        disabled.name = "Disabled".into();
        disabled.chance_percent = 0;
        disabled.tiles[0].cell.ground = Some(TileType::Sand);
        let catalog = WorldTemplates {
            saved: vec![disabled, template],
            load_error: None,
        };
        let generate = || {
            let mut world = flat_world();
            let mut region = 0;
            while catalog.place_region(&mut world, WorldGenerationMode::Debug, 75, region) {
                region += 1;
            }
            world
        };
        let first = generate();
        let second = generate();
        assert_eq!(first.placed_templates, second.placed_templates);
        assert_eq!(first.placed_templates.len(), 8);
        for &position in first.placed_templates.keys() {
            assert!(matches!(
                first.get_tile(position),
                Some(TileType::Dirt | TileType::Stone)
            ));
        }
    }
}
