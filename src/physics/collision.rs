use bevy::prelude::*;
use crate::physics::*;

pub enum ColliderShape {
    Circle(f32),
    // Rect represents half-extents (width/2, height/2)
    Rect(Vec2), 
}

#[derive(Component)]
pub struct Collider {
    pub kind: ColliderShape,
    pub rigidity: f32,
}

impl Collider {
    pub fn circle(radius: f32, rigidity: f32) -> Self {
        Self {
            kind: ColliderShape::Circle(radius),
            rigidity,
        }
    }
    pub fn rect(half_extents: Vec2, rigidity: f32) -> Self {
        Self {
            kind: ColliderShape::Rect(half_extents),
            rigidity,
        }
    }
}

#[derive(Component)]
pub struct StaticBody;

#[derive(Component)]
pub struct DynamicBody {
    pub mass: f32,
    pub net_force: Vec2,
}

impl DynamicBody {
    pub fn new(mass: f32) -> Self {
        Self {
            mass,
            net_force: Vec2::ZERO,
        }
    }
    pub fn apply_force(&mut self, force: Vec2) {
        self.net_force += force;
    }
}

pub fn resolve_static_collisions(
    mut dynamics: Query<(&mut PhysicalTranslation, &mut PreviousPhysicalTranslation, &mut Velocity, &Collider), Without<StaticBody>>,
    statics: Query<(&GlobalTransform, &Collider), With<StaticBody>>
) {
    for (mut dyn_pos, mut dyn_prev_pos, mut dyn_velo, dyn_collider) in &mut dynamics {
        for (stat_transform, stat_collider) in &statics {
            let stat_pos = stat_transform.translation().xy();
            let Some(push) = compute_push(dyn_pos.0, &dyn_collider.kind, stat_pos, &stat_collider.kind) else {
                continue;
            };
            
            let effective_push = push * dyn_collider.rigidity * stat_collider.rigidity;
            dyn_pos.0 += effective_push;
            dyn_prev_pos.0 += effective_push;

            // Slide against the wall by killing velocity strictly in the push direction
            let normal = effective_push.normalize_or_zero();
            let into_wall = dyn_velo.0.dot(normal).min(0.0);
            dyn_velo.0 -= normal * into_wall;
        }
    }
}

pub fn resolve_dynamic_collisions(
    mut dynamics: Query<(&mut PhysicalTranslation, &mut PreviousPhysicalTranslation, &Collider, &DynamicBody), Without<StaticBody>>,
) {
    let mut combinations = dynamics.iter_combinations_mut();
    while let Some([
        (mut pos_a, mut prev_a, col_a, body_a),
        (mut pos_b, mut prev_b, col_b, body_b),
    ]) = combinations.fetch_next()
    {
        let Some(push) = compute_push(pos_a.0, &col_a.kind, pos_b.0, &col_b.kind) else {
            continue;
        };
        
        let effective = push * col_a.rigidity * col_b.rigidity;
        let total_mass = body_a.mass + body_b.mass;
        
        // Push entities apart based on mass, but do NOT transfer velocity.
        // This prevents the "billiard ball" bouncing effect.
        let push_a = effective * (body_b.mass / total_mass);
        let push_b = effective * (body_a.mass / total_mass);
        
        pos_a.0 += push_a;
        prev_a.0 += push_a;
        pos_b.0 -= push_b;
        prev_b.0 -= push_b;
    }
}

/// Returns the push vector to move `pos_a` out of `pos_b`, or None if not overlapping.
fn compute_push(pos_a: Vec2, shape_a: &ColliderShape, pos_b: Vec2, shape_b: &ColliderShape) -> Option<Vec2> {
    match (shape_a, shape_b) {
        (ColliderShape::Circle(r_a), ColliderShape::Circle(r_b)) => {
            let diff = pos_a - pos_b;
            let dist = diff.length();
            let min_dist = r_a + r_b;
            if dist < min_dist && dist > 0.0 {
                Some(diff.normalize() * (min_dist - dist))
            } else {
                None
            }
        }
        (ColliderShape::Rect(ext_a), ColliderShape::Rect(ext_b)) => {
            let diff = pos_a - pos_b;
            let pen_x = (ext_a.x + ext_b.x) - diff.x.abs();
            let pen_y = (ext_a.y + ext_b.y) - diff.y.abs();

            if pen_x > 0.0 && pen_y > 0.0 {
                // Resolve along the axis of least penetration
                if pen_x < pen_y {
                    Some(Vec2::new(pen_x * diff.x.signum(), 0.0))
                } else {
                    Some(Vec2::new(0.0, pen_y * diff.y.signum()))
                }
            } else {
                None
            }
        }
        (ColliderShape::Circle(r), ColliderShape::Rect(ext)) => {
            circle_rect_push(pos_a, *r, pos_b, *ext)
        }
        (ColliderShape::Rect(ext), ColliderShape::Circle(r)) => {
            // Flip the result since A is Rect and B is Circle
            circle_rect_push(pos_b, *r, pos_a, *ext).map(|push| -push)
        }
    }
}

fn circle_rect_push(circle_pos: Vec2, radius: f32, rect_pos: Vec2, rect_extents: Vec2) -> Option<Vec2> {
    // Find the closest point on the rectangle to the circle
    let diff = circle_pos - rect_pos;
    let clamped_diff = diff.clamp(-rect_extents, rect_extents);
    let closest_point = rect_pos + clamped_diff;

    let diff_to_closest = circle_pos - closest_point;
    let dist_squared = diff_to_closest.length_squared();

    if dist_squared < radius * radius {
        let dist = dist_squared.sqrt();
        if dist > 0.0 {
            Some(diff_to_closest.normalize() * (radius - dist))
        } else {
            // Circle center is exactly inside the rect; push it out to the nearest edge
            let pen_x = rect_extents.x - diff.x.abs();
            let pen_y = rect_extents.y - diff.y.abs();
            if pen_x < pen_y {
                Some(Vec2::new((pen_x + radius) * diff.x.signum(), 0.0))
            } else {
                Some(Vec2::new(0.0, (pen_y + radius) * diff.y.signum()))
            }
        }
    } else {
        None
    }
}