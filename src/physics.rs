use bevy::prelude::*;

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app
            .init_resource::<DidFixedTimestepRunThisFrame>()
            .add_systems(PreUpdate, (clear_fixed_timestep_flag, initialize_physics_objects))
            .add_systems(FixedPreUpdate, set_fixed_time_step_flag)
            .add_systems(FixedUpdate, (advance_physics, apply_damping).chain())
            .add_systems(
                RunFixedMainLoop,
                (
                    (interpolate_rendered_transform).chain().in_set(RunFixedMainLoopSystems::AfterFixedMainLoop),
                ),
            );
    }
}

#[derive(Resource, Debug, Deref, DerefMut, Default)]
pub struct DidFixedTimestepRunThisFrame(bool);

#[derive(Debug, Component, Clone, Copy, PartialEq, Default, Deref, DerefMut)]
pub struct Velocity(pub Vec2);

impl Velocity {
    pub fn moving_left(&self) -> bool { self.x < 0.0 && self.x.abs() > self.y.abs() }
    pub fn moving_right(&self) -> bool { self.x > 0.0 && self.x.abs() > self.y.abs() }
    pub fn moving_up(&self) -> bool { self.y > 0.0 && self.y.abs() > self.x.abs() }
    pub fn moving_down(&self) -> bool { self.y < 0.0 && self.y.abs() > self.x.abs() }
    pub fn is_moving(&self) -> bool { self.0 != Vec2::ZERO }
}

#[derive(Debug, Component, Clone, Copy, PartialEq, Default, Deref, DerefMut)]
pub struct PhysicalTranslation(pub Vec2);

#[derive(Debug, Component, Clone, Copy, PartialEq, Default, Deref, DerefMut)]
pub(crate) struct PreviousPhysicalTranslation(Vec2);

#[derive(Component, Default)]
#[require(PhysicalTranslation, PreviousPhysicalTranslation, Velocity)]
pub struct PhysicsObject;

fn clear_fixed_timestep_flag(mut flag: ResMut<DidFixedTimestepRunThisFrame>) { flag.0 = false; }
fn set_fixed_time_step_flag(mut flag: ResMut<DidFixedTimestepRunThisFrame>) { flag.0 = true; }

fn advance_physics(
    fixed_time: Res<Time<Fixed>>,
    mut query: Query<(
        &mut PhysicalTranslation,
        &mut PreviousPhysicalTranslation,
        &mut Velocity,
    )>,
) {
    for (mut current_physical_translation, mut previous_physical_translation, mut velocity) in query.iter_mut() {
        if velocity.0.length() < 0.01 { velocity.0 = Vec2::ZERO }

        // Integrate velocity
        previous_physical_translation.0 = current_physical_translation.0;
        current_physical_translation.0 += velocity.0 * fixed_time.delta_secs();
    }
}

/// Equivalent to roughly 0.85 damping per 1/60th of a second, but independent
/// of the render frame rate and fixed-step frequency.
const VELOCITY_DAMPING_RATE: f32 = 9.75;

fn apply_damping(
    fixed_time: Res<Time<Fixed>>,
    mut query: Query<&mut Velocity, With<PhysicsObject>>,
) {
    let damping_factor = (-VELOCITY_DAMPING_RATE * fixed_time.delta_secs()).exp();
    for mut velocity in query.iter_mut() {
        velocity.0 *= damping_factor;
    }
}

fn interpolate_rendered_transform(
    fixed_time: Res<Time<Fixed>>,
    mut query: Query<(&mut Transform, &PhysicalTranslation, &PreviousPhysicalTranslation)>,
) {
    for (mut transform, current_physical_translation, previous_physical_translation) in query.iter_mut() {
        let alpha = fixed_time.overstep_fraction();
        let rendered_translation = previous_physical_translation.0.lerp(current_physical_translation.0, alpha);
        transform.translation.x = rendered_translation.x;
        transform.translation.y = rendered_translation.y;
    }
}

fn initialize_physics_objects(
    mut query: Query<(&Transform, &mut PhysicalTranslation, &mut PreviousPhysicalTranslation), Added<PhysicsObject>>
) {
    for (transform, mut phys, mut prev) in &mut query {
        let pos = transform.translation.xy();
        phys.0 = pos;
        prev.0 = pos;
    }
}

/// Returns true if the fixed timestep ran this frame.
/// Used as a run condition for systems like `clear_input`.
pub fn did_fixed_timestep_run_this_frame(
    did_fixed_timestep_run_this_frame: Res<DidFixedTimestepRunThisFrame>,
) -> bool {
    did_fixed_timestep_run_this_frame.0
}
