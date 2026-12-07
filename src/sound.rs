use std::collections::HashMap;

use bevy::{
    asset::io::file::FileAssetReader,
    audio::{SpatialScale, Volume},
    camera::CameraUpdateSystems,
    prelude::*,
    transform::TransformSystems,
    window::PrimaryWindow,
};
use bevy_inspector_egui::bevy_egui::{
    EguiContexts, EguiPostUpdateSet, EguiPrimaryContextPass, egui,
};

use crate::{debug::DisplayMode, player::player_camera::PlayerCamera, world_control::TILE_SIZE};

pub(crate) struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SoundAssets>()
            .add_message::<PlaySound>()
            .add_systems(PostUpdate, play_sounds.before(TransformSystems::Propagate))
            .configure_sets(
                PostUpdate,
                EguiPostUpdateSet::EndPass
                    .after(CameraUpdateSystems)
                    .after(TransformSystems::Propagate),
            )
            .add_systems(EguiPrimaryContextPass, draw_sound_labels);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SoundLocation {
    World(Vec2),
    Global,
}

#[derive(Message, Clone, Copy)]
pub(crate) struct PlaySound {
    name: &'static str,
    location: SoundLocation,
    volume: f32,
    fallback: Option<&'static str>,
    spatial: bool,
}

impl PlaySound {
    pub(crate) fn new(name: &'static str, location: SoundLocation, volume: f32) -> Self {
        Self {
            name,
            location,
            volume,
            fallback: None,
            spatial: false,
        }
    }

    pub(crate) fn spatial(name: &'static str, position: Vec2, volume: f32) -> Self {
        Self {
            spatial: true,
            ..Self::new(name, SoundLocation::World(position), volume)
        }
    }

    pub(crate) fn with_fallback(mut self, fallback: &'static str) -> Self {
        self.fallback = Some(fallback);
        self
    }
}

#[derive(Component)]
pub(crate) struct LoopingSound {
    pub name: &'static str,
    pub location: SoundLocation,
}

#[derive(Resource, Default)]
pub(crate) struct SoundAssets(HashMap<&'static str, Option<Handle<AudioSource>>>);

impl SoundAssets {
    pub(crate) fn load(
        &mut self,
        asset_server: &AssetServer,
        name: &'static str,
    ) -> Option<Handle<AudioSource>> {
        self.0
            .entry(name)
            .or_insert_with(|| {
                let path = format!("sounds/{name}.wav");
                FileAssetReader::get_base_path()
                    .join("assets")
                    .join(&path)
                    .is_file()
                    .then(|| asset_server.load(path))
            })
            .clone()
    }

    fn has_clip(&self, asset_server: &AssetServer, name: &str) -> bool {
        self.0
            .get(name)
            .and_then(Option::as_ref)
            .is_some_and(|handle| !asset_server.load_state(handle.id()).is_failed())
    }
}

fn play_sounds(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut assets: ResMut<SoundAssets>,
    mut cues: MessageReader<PlaySound>,
) {
    for cue in cues.read() {
        let source = assets.load(&asset_server, cue.name).or_else(|| {
            cue.fallback
                .and_then(|name| assets.load(&asset_server, name))
        });
        if let Some(source) = source {
            let mut playback = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(cue.volume));
            let mut voice = commands.spawn(AudioPlayer::new(source));
            if cue.spatial
                && let SoundLocation::World(position) = cue.location
            {
                playback = playback
                    .with_spatial(true)
                    .with_spatial_scale(SpatialScale::new_2d(0.5 / TILE_SIZE));
                voice.insert(Transform::from_translation(position.extend(0.0)));
            }
            voice.insert(playback);
        }
    }
}

const LABEL_LIFETIME: f64 = 0.55;
const MISSING_CLIP_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 96, 96);

fn draw_sound_labels(
    mut contexts: EguiContexts,
    mode: Res<DisplayMode>,
    time: Res<Time<Real>>,
    asset_server: Res<AssetServer>,
    assets: Res<SoundAssets>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    loops: Query<&LoopingSound>,
    mut cues: MessageReader<PlaySound>,
    mut recent: Local<Vec<(PlaySound, f64)>>,
) {
    if !matches!(*mode, DisplayMode::Debug) {
        cues.clear();
        recent.clear();
        return;
    }

    let now = time.elapsed_secs_f64();
    recent.retain(|(_, until)| *until > now);
    recent.extend(cues.read().map(|cue| (*cue, now + LABEL_LIFETIME)));

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let screen = ctx.content_rect();
    let painter = ctx
        .layer_painter(egui::LayerId::background())
        .with_clip_rect(screen);
    let projection = windows.single().ok().zip(cameras.single().ok());
    let mut world_rows = HashMap::new();
    let mut global = Vec::new();
    let label_color = |name: &str| {
        if assets.has_clip(&asset_server, name) {
            egui::Color32::WHITE
        } else {
            MISSING_CLIP_COLOR
        }
    };
    let labels = loops
        .iter()
        .map(|sound| (sound.name, sound.location))
        .chain(recent.iter().map(|(cue, _)| (cue.name, cue.location)));
    for (name, location) in labels {
        match location {
            SoundLocation::World(position) => {
                let Some((window, (camera, transform))) = projection else {
                    continue;
                };
                let Ok(point) = camera.world_to_viewport(transform, position.extend(0.0)) else {
                    continue;
                };
                let scale = window.scale_factor() / ctx.pixels_per_point();
                let point = egui::pos2(point.x * scale, point.y * scale);
                if screen.contains(point) {
                    let row = world_rows
                        .entry((point.x.round() as i32, point.y.round() as i32))
                        .or_insert(point.y + 4.0);
                    let rect = draw_label(
                        &painter,
                        name,
                        label_color(name),
                        egui::pos2(point.x, *row),
                        egui::Align2::CENTER_TOP,
                    );
                    *row = rect.bottom() + 2.0;
                }
            }
            SoundLocation::Global => global.push(name),
        }
    }

    global.sort_unstable();
    global.dedup();
    let mut anchor = screen.center_bottom() - egui::vec2(0.0, 12.0);
    for name in global.into_iter().rev() {
        let rect = draw_label(
            &painter,
            name,
            label_color(name),
            anchor,
            egui::Align2::CENTER_BOTTOM,
        );
        anchor.y = rect.top() - 4.0;
    }
}

fn draw_label(
    painter: &egui::Painter,
    name: &str,
    color: egui::Color32,
    anchor: egui::Pos2,
    align: egui::Align2,
) -> egui::Rect {
    let text = painter.layout_no_wrap(name.to_string(), egui::FontId::monospace(12.0), color);
    let padding = egui::vec2(5.0, 2.0);
    let rect = align.anchor_size(anchor, text.size() + padding * 2.0);
    painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(215));
    painter.galley(rect.min + padding, text, color);
    rect
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
    use bevy_inspector_egui::bevy_egui::{EguiContext, EguiUserTextures, PrimaryEguiContext};

    use super::*;

    #[test]
    fn debug_draws_missing_clips_at_their_sources_and_lists_global_audio() {
        let mut app = App::new();
        app.add_plugins((AssetPlugin::default(), SoundPlugin))
            .init_resource::<Time<Real>>()
            .init_resource::<EguiUserTextures>()
            .insert_resource(DisplayMode::Debug);
        let world = app.world_mut();
        world.spawn((Window::default(), PrimaryWindow));
        world.spawn((
            Camera {
                computed: ComputedCameraValues {
                    clip_from_view: Mat4::IDENTITY,
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(800, 600),
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                ..default()
            },
            PlayerCamera { decay_rate: 0.0 },
        ));
        let context = world
            .spawn((EguiContext::default(), PrimaryEguiContext))
            .get_mut::<EguiContext>()
            .unwrap()
            .get_mut()
            .clone();
        world.spawn(LoopingSound {
            name: "field_theme",
            location: SoundLocation::Global,
        });
        world.resource_mut::<SoundAssets>().0.extend([
            ("player_footstep", None),
            ("grass_rustle", None),
            ("wind_gust", None),
            ("field_theme", Some(Handle::default())),
        ]);
        world.write_message(PlaySound::new(
            "player_footstep",
            SoundLocation::World(Vec2::ZERO),
            0.7,
        ));
        world.write_message(PlaySound::spatial("grass_rustle", Vec2::ZERO, 0.32));
        world.write_message(PlaySound::new("wind_gust", SoundLocation::Global, 0.2));
        app.update();

        let labels = |app: &mut App| -> HashMap<String, (egui::Pos2, egui::Color32)> {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..default()
            };
            context
                .run_ui(input, |_| {
                    app.world_mut().run_schedule(EguiPrimaryContextPass)
                })
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(text) => Some((
                        text.galley.text().to_owned(),
                        (
                            text.pos + egui::vec2(text.galley.size().x / 2.0, 0.0),
                            text.fallback_color,
                        ),
                    )),
                    _ => None,
                })
                .collect()
        };

        let debug = labels(&mut app);
        assert_eq!(
            debug["player_footstep"],
            (egui::pos2(400.0, 306.0), MISSING_CLIP_COLOR),
        );
        assert!(debug["grass_rustle"].0.y > debug["player_footstep"].0.y);
        assert_eq!(debug["wind_gust"].1, MISSING_CLIP_COLOR);
        assert_eq!(debug["field_theme"].1, egui::Color32::WHITE);
        assert!((530.0..600.0).contains(&debug["field_theme"].0.y));

        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs(1));
        let after_step = labels(&mut app);
        assert_eq!(after_step.len(), 1);
        assert!(after_step.contains_key("field_theme"));

        for mode in [DisplayMode::Normal, DisplayMode::Developer] {
            app.insert_resource(mode);
            assert!(labels(&mut app).is_empty());
        }
    }
}
