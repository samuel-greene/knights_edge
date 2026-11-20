use crate::world_generation::{BiomeType, FoliageType, TileType};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Brush {
    Ground(TileType),
    Water,
    Foliage(FoliageType),
    ClearFoliage,
    Sprite,
    SubmergedSprite,
}

impl Default for Brush {
    fn default() -> Self {
        Self::Ground(TileType::Stone)
    }
}

pub(super) const GROUNDS: [Brush; 8] = [
    Brush::Ground(TileType::Stone),
    Brush::Ground(TileType::Dirt),
    Brush::Ground(TileType::Sand),
    Brush::Ground(TileType::Grass),
    Brush::Ground(TileType::LushGrass),
    Brush::Ground(TileType::DryGrass),
    Brush::Ground(TileType::TundraGrass),
    Brush::Ground(TileType::Snow),
];

pub(super) const PROPS: [Brush; 15] = [
    Brush::Sprite,
    Brush::SubmergedSprite,
    Brush::ClearFoliage,
    Brush::Foliage(FoliageType::BerryBush),
    Brush::Foliage(FoliageType::OakTree),
    Brush::Foliage(FoliageType::BirchTree),
    Brush::Foliage(FoliageType::SpruceTree),
    Brush::Foliage(FoliageType::Stone),
    Brush::Foliage(FoliageType::SmallCactus),
    Brush::Foliage(FoliageType::PinkFlower),
    Brush::Foliage(FoliageType::Dandelion),
    Brush::Foliage(FoliageType::SmallFlowers),
    Brush::Foliage(FoliageType::TallGrass),
    Brush::Foliage(FoliageType::DenseGrass),
    Brush::Foliage(FoliageType::DeadGrass),
];

impl Brush {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Ground(kind) => match kind {
                TileType::Stone => "Stone ground",
                TileType::Dirt => "Dirt",
                TileType::Sand => "Sand",
                TileType::Grass => "Grass",
                TileType::LushGrass => "Lush grass",
                TileType::DryGrass => "Dry grass",
                TileType::TundraGrass => "Tundra grass",
                TileType::Snow => "Snow",
                TileType::Water => "Water",
            },
            Self::Water => "Water",
            Self::Foliage(kind) => match kind {
                FoliageType::OakTree => "Oak tree",
                FoliageType::BirchTree => "Birch tree",
                FoliageType::SpruceTree => "Spruce tree",
                FoliageType::Stone => "Loose stone",
                FoliageType::SmallCactus => "Small cactus",
                FoliageType::PinkFlower => "Pink flower",
                FoliageType::Dandelion => "Dandelion",
                FoliageType::SmallFlowers => "Small flowers",
                FoliageType::TallGrass => "Tall grass",
                FoliageType::DenseGrass => "Dense grass",
                FoliageType::DeadGrass => "Dead grass",
                FoliageType::BerryBush => "Berry bush",
            },
            Self::ClearFoliage => "Clear foliage",
            Self::Sprite => "PNG sprite",
            Self::SubmergedSprite => "Underwater PNG sprite",
        }
    }
}

pub(super) const BIOMES: [Option<BiomeType>; 10] = [
    None,
    Some(BiomeType::Plains),
    Some(BiomeType::Forest),
    Some(BiomeType::Beach),
    Some(BiomeType::DryScrub),
    Some(BiomeType::Desert),
    Some(BiomeType::ScorchedDesert),
    Some(BiomeType::Taiga),
    Some(BiomeType::Tundra),
    Some(BiomeType::Snow),
];

pub(super) fn biome_label(biome: Option<BiomeType>) -> &'static str {
    match biome {
        None => "Any land biome",
        Some(BiomeType::Plains) => "Plains",
        Some(BiomeType::Forest) => "Forest",
        Some(BiomeType::Beach) => "Beach",
        Some(BiomeType::DryScrub) => "Dry scrub",
        Some(BiomeType::Desert) => "Desert",
        Some(BiomeType::ScorchedDesert) => "Scorched desert",
        Some(BiomeType::Taiga) => "Taiga",
        Some(BiomeType::Tundra) => "Tundra",
        Some(BiomeType::Snow) => "Snow",
        Some(BiomeType::Ocean) => "Ocean",
        Some(BiomeType::River) => "River",
    }
}
