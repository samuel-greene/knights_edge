use bevy::prelude::*;
use bevy_light_2d::prelude::*;

pub struct DayCyclePlugin;

impl Plugin for DayCyclePlugin {
    fn build(&self, app: &mut App) {
        app
            .add_systems(Update, update_day_cycle.run_if(crate::world_generation::world_is_ready))
            .insert_resource(DayCycle {
                current_time: 0.25,
                cycle_duration_seconds: 60.0,
                day: 0,
                enabled: false
            });
    }
}

#[derive(Default, Resource)]
pub struct DayCycle {
    pub current_time: f32, // 0.0 to 1.0 (0.0 = Midnight, 0.5 = Noon)
    pub cycle_duration_seconds: f32, // How long a full day takes in real seconds
    /// Completed in-game days since this play session began.
    pub day: u32,
    pub enabled: bool
}

pub(crate) fn update_day_cycle(
    time: Res<Time>,
    mut day_cycle: ResMut<DayCycle>,
    mut query: Query<&mut Light2d>
) {
    if !day_cycle.enabled {
        return
    }
    day_cycle.current_time += time.delta().as_secs_f32() / day_cycle.cycle_duration_seconds;
    while day_cycle.current_time >= 1.0 {
        day_cycle.current_time -= 1.0;
        day_cycle.day = day_cycle.day.saturating_add(1);
    }

    let moonlight = Color::srgba(0.40, 0.40, 0.50, 1.0);

    let t = day_cycle.current_time;

    // 2. Define the colors and intensities for different times of day
    // (Values range from dark blues at night to bright whites or golden oranges)
    let (target_color, target_brightness) = if t < 0.2 {
        // Midnight to Dawn transition
        (moonlight, 0.1)
    } else if t < 0.3 {
        // Dawn / Sunrise: Smoothly shift from night sky to morning orange
        let progress = (t - 0.2) / 0.1;
        let c = mix_color(moonlight, Color::srgba(0.9, 0.6, 0.4, 1.0), progress);
        let b = lerp(0.1, 0.8, progress);
        (c, b)
    } else if t < 0.7 {
        // Day / Noon: Clear bright daylight
        let progress = (t - 0.3) / 0.4;
        let c = mix_color(Color::srgba(0.9, 0.6, 0.4, 1.0), Color::WHITE, progress);
        let b = lerp(0.8, 1.0, progress);
        (c, b)
    } else if t < 0.8 {
        // Dusk / Sunset: Shift down to twilight pink/purple
        let progress = (t - 0.7) / 0.1;
        let c = mix_color(Color::WHITE, Color::srgba(0.4, 0.2, 0.5, 1.0), progress);
        let b = lerp(1.0, 0.4, progress);
        (c, b)
    } else {
        // Nightfall: Back to midnight blue
        let progress = (t - 0.8) / 0.2;
        let c = mix_color(Color::srgba(0.4, 0.2, 0.5, 1.0), moonlight, progress);
        let b = lerp(0.4, 0.1, progress);
        (c, b)
    };

    // 3. Apply the calculated transitions to the AmbientLight2d components
    for mut ambient in &mut query {
        ambient.ambient_light.color = target_color;
        ambient.ambient_light.brightness = target_brightness;
    }
}

// Helper linear interpolation function for intensities
fn lerp(start: f32, end: f32, t: f32) -> f32 {
    start + (end - start) * t
}

// Helper color mixing function using Srgba channels
fn mix_color(start: Color, end: Color, t: f32) -> Color {
    let start_rgba = start.to_srgba();
    let end_rgba = end.to_srgba();
    
    Color::srgba(
        lerp(start_rgba.red, end_rgba.red, t),
        lerp(start_rgba.green, end_rgba.green, t),
        lerp(start_rgba.blue, end_rgba.blue, t),
        lerp(start_rgba.alpha, end_rgba.alpha, t),
    )
}
