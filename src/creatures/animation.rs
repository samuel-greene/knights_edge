//! Four-cardinal animal sheets: one direction per row, frames across columns.
use std::collections::HashMap;

use bevy::prelude::*;

use super::{
    ai::{Activity, CreatureAiState, DailyTask},
    behavior::Navigation,
    definition::BehaviorSettings,
};
use crate::{physics::PhysicalTranslation, world_control::tile_to_world};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardinalDirection {
    South,
    North,
    West,
    East,
}

impl CardinalDirection {
    fn from_movement(direction: Vec2) -> Self {
        if direction.x.abs() > direction.y.abs() {
            if direction.x > 0.0 {
                Self::East
            } else {
                Self::West
            }
        } else if direction.y > 0.0 {
            Self::North
        } else {
            Self::South
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimalAnimation {
    Idle,
    Walk,
    Run,
    Forage,
    Sleep,
    Mate,
    Attack,
    Hurt,
    Death,
}

#[derive(Debug, Clone, Copy)]
pub enum Playback {
    Loop,
    Once,
    HoldLastFrame,
}

#[derive(Debug)]
pub struct SheetClip {
    pub image: &'static str,
    pub columns: u32,
    pub fps: f32,
    pub playback: Playback,
}

#[derive(Debug)]
pub struct AnimalAnimationSet {
    pub frame_size: UVec2,
    /// Top-to-bottom row order; each cardinal direction must appear once.
    pub rows: [CardinalDirection; 4],
    /// Idle is required. Other missing clips fall back to Idle; Run tries Walk first.
    pub clips: &'static [(AnimalAnimation, SheetClip)],
}

impl AnimalAnimationSet {
    fn clip(&self, kind: AnimalAnimation) -> Option<&SheetClip> {
        self.clips
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, clip)| clip)
    }

    fn resolve(&self, requested: AnimalAnimation) -> (AnimalAnimation, &SheetClip) {
        let fallback = if requested == AnimalAnimation::Run {
            AnimalAnimation::Walk
        } else {
            AnimalAnimation::Idle
        };
        [requested, fallback, AnimalAnimation::Idle]
            .into_iter()
            .find_map(|kind| self.clip(kind).map(|clip| (kind, clip)))
            .expect("animal animation sets require an Idle clip")
    }
}

#[derive(Component, Debug)]
pub struct AnimalAnimationPlayer {
    pub set: &'static AnimalAnimationSet,
    pub facing: CardinalDirection,
    pub current: Option<AnimalAnimation>,
    /// Column within the current direction's row.
    pub frame: u32,
    requested: Option<AnimalAnimation>,
    elapsed: f32,
}

impl AnimalAnimationPlayer {
    pub fn new(set: &'static AnimalAnimationSet) -> Self {
        assert!(set.frame_size.min_element() > 0);
        assert!(set.clip(AnimalAnimation::Idle).is_some());
        for direction in [
            CardinalDirection::South,
            CardinalDirection::North,
            CardinalDirection::West,
            CardinalDirection::East,
        ] {
            assert_eq!(set.rows.iter().filter(|&&row| row == direction).count(), 1);
        }
        assert!(
            set.clips
                .iter()
                .all(|(_, clip)| clip.columns > 0 && clip.fps.is_finite() && clip.fps > 0.0)
        );
        Self {
            set,
            facing: CardinalDirection::South,
            current: None,
            frame: 0,
            requested: None,
            elapsed: 0.0,
        }
    }

    /// Trigger/retrigger a species clip, e.g. Hurt or Death. Returns false if absent.
    pub fn play(&mut self, kind: AnimalAnimation) -> bool {
        if self.set.clip(kind).is_none() {
            return false;
        }
        self.requested = Some(kind);
        self.current = None;
        true
    }

    pub fn resume_locomotion(&mut self) {
        self.requested = None;
    }

    fn advance(&mut self, desired: AnimalAnimation, seconds: f32) -> (AnimalAnimation, usize) {
        let (kind, clip) = self.set.resolve(self.requested.unwrap_or(desired));
        if self.current != Some(kind) {
            self.current = Some(kind);
            self.elapsed = 0.0;
        }
        self.elapsed += seconds.max(0.0);
        let duration = clip.columns as f32 / clip.fps;
        match clip.playback {
            Playback::Loop => {
                self.elapsed %= duration;
            }
            Playback::Once => {
                if self.elapsed >= duration {
                    self.requested = None;
                }
                self.elapsed = self.elapsed.min(duration);
            }
            Playback::HoldLastFrame => {
                self.elapsed = self.elapsed.min(duration);
            }
        }
        self.frame = ((self.elapsed * clip.fps).floor() as u32).min(clip.columns - 1);
        let row = self
            .set
            .rows
            .iter()
            .position(|&direction| direction == self.facing)
            .unwrap();
        (kind, row * clip.columns as usize + self.frame as usize)
    }
}

#[derive(Resource, Default)]
struct AnimalAnimationCache {
    images: HashMap<&'static str, Handle<Image>>,
    layouts: HashMap<(UVec2, u32), Handle<TextureAtlasLayout>>,
}

pub struct AnimalAnimationPlugin;

impl Plugin for AnimalAnimationPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<TextureAtlasLayout>()
            .init_resource::<AnimalAnimationCache>()
            .add_systems(
                Update,
                animate_animals.after(super::behavior::sync_creature_visuals),
            );
    }
}

fn animate_animals(
    time: Res<Time>,
    assets: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut cache: ResMut<AnimalAnimationCache>,
    mut animals: Query<(
        &PhysicalTranslation,
        &Navigation,
        &BehaviorSettings,
        &CreatureAiState,
        &mut AnimalAnimationPlayer,
        &mut Sprite,
    )>,
) {
    for (position, nav, settings, state, mut player, mut sprite) in &mut animals {
        // Use the physical path, not camera/projection coordinates or per-frame
        // transform deltas (which are zero between fixed simulation ticks).
        let direction = nav
            .remaining()
            .iter()
            .map(|&tile| tile_to_world(tile) - position.0)
            .find(|delta| delta.length_squared() > 0.0001);
        let moving = nav.speed > 0.0 && direction.is_some();
        if moving {
            player.facing = CardinalDirection::from_movement(direction.unwrap());
        }
        let desired = if moving {
            if matches!(state.activity, Activity::Escaping { .. })
                || nav.speed > settings.walk_speed * 1.25
            {
                AnimalAnimation::Run
            } else {
                AnimalAnimation::Walk
            }
        } else {
            match state.activity {
                Activity::Scheduled(DailyTask::Sleep) => AnimalAnimation::Sleep,
                Activity::Scheduled(DailyTask::Forage) if nav.harvest_seconds > 0.0 => {
                    AnimalAnimation::Forage
                }
                Activity::Mating { .. } => AnimalAnimation::Mate,
                _ => AnimalAnimation::Idle,
            }
        };
        let (kind, index) = player.advance(desired, time.delta_secs());
        let clip = player.set.clip(kind).unwrap();
        let image = cache
            .images
            .entry(clip.image)
            .or_insert_with(|| assets.load(clip.image))
            .clone();
        let layout = cache
            .layouts
            .entry((player.set.frame_size, clip.columns))
            .or_insert_with(|| {
                layouts.add(TextureAtlasLayout::from_grid(
                    player.set.frame_size,
                    clip.columns,
                    4,
                    None,
                    None,
                ))
            })
            .clone();
        // Keep a single rectangular frame at the species' configured world size.
        if sprite.image != image {
            sprite.image = image;
        }
        if sprite
            .texture_atlas
            .as_ref()
            .is_none_or(|atlas| atlas.layout != layout || atlas.index != index)
        {
            sprite.texture_atlas = Some(TextureAtlas { layout, index });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::deer;
    use bevy::{asset::AssetPlugin, time::TimeUpdateStrategy};

    #[test]
    fn another_animals_row_order_columns_and_missing_clips_work() {
        static SET: AnimalAnimationSet = AnimalAnimationSet {
            frame_size: UVec2::new(16, 24),
            rows: [
                CardinalDirection::East,
                CardinalDirection::West,
                CardinalDirection::South,
                CardinalDirection::North,
            ],
            clips: &[
                (
                    AnimalAnimation::Idle,
                    SheetClip {
                        image: "unused_idle.png",
                        columns: 3,
                        fps: 4.0,
                        playback: Playback::Loop,
                    },
                ),
                (
                    AnimalAnimation::Walk,
                    SheetClip {
                        image: "unused_walk.png",
                        columns: 5,
                        fps: 10.0,
                        playback: Playback::Loop,
                    },
                ),
            ],
        };
        let mut player = AnimalAnimationPlayer::new(&SET);
        player.facing = CardinalDirection::East;
        assert_eq!(
            player.advance(AnimalAnimation::Run, 0.2),
            (AnimalAnimation::Walk, 2)
        );
        player.facing = CardinalDirection::North;
        assert_eq!(
            player.advance(AnimalAnimation::Run, 0.0),
            (AnimalAnimation::Walk, 17)
        );
        assert_eq!(
            player.advance(AnimalAnimation::Sleep, 0.0),
            (AnimalAnimation::Idle, 9)
        );
        assert!(!player.play(AnimalAnimation::Attack));
    }

    #[test]
    fn hurt_returns_to_locomotion_and_death_holds_last_frame() {
        let mut player = AnimalAnimationPlayer::new(&deer::ANIMATIONS);
        assert!(player.play(AnimalAnimation::Hurt));
        assert_eq!(
            player.advance(AnimalAnimation::Run, 1.0),
            (AnimalAnimation::Hurt, 3)
        );
        assert_eq!(
            player.advance(AnimalAnimation::Run, 0.0),
            (AnimalAnimation::Run, 0)
        );
        assert!(player.play(AnimalAnimation::Death));
        assert_eq!(
            player.advance(AnimalAnimation::Idle, 10.0),
            (AnimalAnimation::Death, 6)
        );
        assert_eq!(
            player.advance(AnimalAnimation::Run, 10.0),
            (AnimalAnimation::Death, 6)
        );
        player.resume_locomotion();
        assert_eq!(
            player.advance(AnimalAnimation::Idle, 0.0),
            (AnimalAnimation::Idle, 0)
        );
    }

    #[test]
    fn every_deer_sheet_matches_its_declared_grid() {
        for (_, clip) in deer::ANIMATIONS.clips {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join(clip.image);
            let bytes = std::fs::read(path).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
            let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
            assert_eq!(
                width,
                deer::ANIMATIONS.frame_size.x * clip.columns,
                "{}",
                clip.image
            );
            assert_eq!(height, deer::ANIMATIONS.frame_size.y * 4, "{}", clip.image);
        }
    }

    #[test]
    fn sprite_playback_switches_idle_walk_run_and_retains_stopped_facing() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(0.125),
            ))
            .add_plugins(AnimalAnimationPlugin);
        let animal = app
            .world_mut()
            .spawn((
                PhysicalTranslation(tile_to_world(IVec2::ONE)),
                Navigation::default(),
                BehaviorSettings::default(),
                CreatureAiState::default(),
                AnimalAnimationPlayer::new(&deer::ANIMATIONS),
                Sprite::default(),
            ))
            .id();
        app.update();
        let idle_image = app.world().get::<Sprite>(animal).unwrap().image.clone();
        {
            let mut nav = app.world_mut().get_mut::<Navigation>(animal).unwrap();
            nav.path = vec![IVec2::new(2, 1)];
            nav.speed = 24.0;
        }
        app.update();
        assert_eq!(
            app.world()
                .get::<AnimalAnimationPlayer>(animal)
                .unwrap()
                .current,
            Some(AnimalAnimation::Walk)
        );
        let walk_image = app.world().get::<Sprite>(animal).unwrap().image.clone();
        assert_ne!(walk_image, idle_image);
        assert!(
            (18..24).contains(
                &app.world()
                    .get::<Sprite>(animal)
                    .unwrap()
                    .texture_atlas
                    .as_ref()
                    .unwrap()
                    .index
            )
        );
        let before = app
            .world()
            .get::<Sprite>(animal)
            .unwrap()
            .texture_atlas
            .as_ref()
            .unwrap()
            .index;
        app.update();
        assert_ne!(
            app.world()
                .get::<Sprite>(animal)
                .unwrap()
                .texture_atlas
                .as_ref()
                .unwrap()
                .index,
            before
        );
        app.world_mut()
            .get_mut::<CreatureAiState>(animal)
            .unwrap()
            .activity = Activity::Escaping { predator: animal };
        {
            let mut nav = app.world_mut().get_mut::<Navigation>(animal).unwrap();
            nav.path = vec![IVec2::new(1, 2)];
            nav.speed = 64.0;
        }
        app.update();
        assert_eq!(
            app.world()
                .get::<AnimalAnimationPlayer>(animal)
                .unwrap()
                .current,
            Some(AnimalAnimation::Run)
        );
        assert!(
            (6..12).contains(
                &app.world()
                    .get::<Sprite>(animal)
                    .unwrap()
                    .texture_atlas
                    .as_ref()
                    .unwrap()
                    .index
            )
        );
        app.world_mut()
            .get_mut::<Navigation>(animal)
            .unwrap()
            .path
            .clear();
        app.update();
        let player = app.world().get::<AnimalAnimationPlayer>(animal).unwrap();
        assert_eq!(player.current, Some(AnimalAnimation::Idle));
        assert_eq!(player.facing, CardinalDirection::North);
        assert!(
            (4..8).contains(
                &app.world()
                    .get::<Sprite>(animal)
                    .unwrap()
                    .texture_atlas
                    .as_ref()
                    .unwrap()
                    .index
            )
        );
        assert_eq!(
            app.world().resource::<AnimalAnimationCache>().layouts.len(),
            2
        );
    }
}
