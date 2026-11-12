#import bevy_ecs_tilemap::common::process_fragment
#import bevy_ecs_tilemap::vertex_output::MeshVertexOutput
#import bevy_sprite::mesh2d_view_bindings::{view, globals}

struct OverlayMaterial {
    scale: f32,
};

// Must match WaterSurfaceSettings in world_rendering.rs.
struct WaterSurfaceSettings {
    flow_direction: vec2<f32>,
    flow_speed: f32,
    base_frequency: f32,
    pixel_size: f32,
    ridge_sharpness: f32,
    detail_multiplier: f32,
    color_levels: f32,
    turbulence_spacing: f32,
    turbulence_density: f32,
    turbulence_radius: f32,
    turbulence_frequency: f32,
    turbulence_strength: f32,
    seed: f32,
    enabled: u32,
    padding: f32,
};

@group(3) @binding(0) var<uniform> material: OverlayMaterial;
@group(3) @binding(1) var overlay_texture: texture_2d<f32>;
@group(3) @binding(2) var overlay_sampler: sampler;
@group(3) @binding(3) var<uniform> water: WaterSurfaceSettings;
// RGB is the new grass palette in linear space; W is its strength (zero for other terrain).
@group(3) @binding(4) var<uniform> grass_recolor: vec4<f32>;

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let projected = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return -1.0 + 2.0 * fract(sin(projected) * 43758.5453123);
}

fn random22(p: vec2<f32>) -> vec2<f32> {
    return hash22(p) * 0.5 + 0.5;
}

fn perlin_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = dot(hash22(i), f);
    let b = dot(hash22(i + vec2<f32>(1.0, 0.0)), f - vec2<f32>(1.0, 0.0));
    let c = dot(hash22(i + vec2<f32>(0.0, 1.0)), f - vec2<f32>(0.0, 1.0));
    let d = dot(hash22(i + vec2<f32>(1.0, 1.0)), f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y) * 0.5 + 0.5;
}

fn ridged_noise(p: vec2<f32>, sharpness: f32) -> f32 {
    let n = perlin_noise(p) * 2.0 - 1.0;
    return pow(clamp(1.0 - abs(n), 0.0, 1.0), sharpness);
}

// Returns influence, local ripple height, and foam. Points stay fixed on the
// riverbed; only their ripples move. Inspect adjacent cells so zones do not
// disappear or clip when a fragment crosses a cell or tilemap boundary.
fn turbulence_at(position: vec2<f32>, flow: vec2<f32>, time: f32) -> vec3<f32> {
    let spacing = max(water.turbulence_spacing, 1.0);
    // Three radii of downstream wake fit within the neighboring-cell search.
    let radius = clamp(water.turbulence_radius, 0.01, spacing * 0.3);
    let cell = floor(position / spacing);
    let perpendicular = vec2<f32>(-flow.y, flow.x);
    var result = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y = y + 1) {
        for (var x = -1; x <= 1; x = x + 1) {
            let candidate = cell + vec2<f32>(f32(x), f32(y));
            let random = random22(candidate + vec2<f32>(water.seed, 19.37));
            if random.x >= clamp(water.turbulence_density, 0.0, 1.0) {
                continue;
            }
            let jitter = random22(candidate + vec2<f32>(73.1, water.seed + 47.9));
            let point = (candidate + vec2<f32>(0.2) + jitter * 0.6) * spacing;
            let relative = position - point;
            let along = dot(relative, flow);
            let across = dot(relative, perpendicular);
            let core = 1.0 - smoothstep(radius * 0.15, radius, length(relative));
            let downstream = smoothstep(-radius * 0.25, radius * 0.35, along)
                * (1.0 - smoothstep(radius, radius * 3.0, along));
            let wake_width = radius * (0.35 + 0.3 * clamp(along / (radius * 3.0), 0.0, 1.0));
            let wake = downstream * (1.0 - smoothstep(wake_width * 0.2, wake_width, abs(across)));
            let influence = clamp(max(core, wake * 0.75) * water.turbulence_strength, 0.0, 1.0);
            if influence <= 0.001 {
                continue;
            }
            // Finer, faster waves around the fixed obstacle, with a lateral
            // wobble and a second layer to break up regular concentric rings.
            let phase = random.y * 6.2831853;
            let frequency = max(water.base_frequency, 0.0001)
                * max(water.turbulence_frequency, 1.0) * (1.0 + jitter.x * 0.4);
            let wobble = perpendicular * sin(along / radius * 3.0 - time * 2.5 + phase) * radius * 0.12;
            let moving = relative + wobble - flow * time * water.flow_speed * 1.6;
            let first = ridged_noise(moving * frequency + vec2<f32>(phase), max(water.ridge_sharpness, 0.1));
            let second = ridged_noise(moving * frequency * 1.7 + perpendicular * time * 0.2, 2.0);
            let height = mix(first, second, 0.4);
            let foam = smoothstep(0.80, 0.95, height) * influence;
            if influence > result.x {
                result = vec3<f32>(influence, height, foam);
            }
        }
    }
    return result;
}

fn water_surface(world_position: vec2<f32>) -> vec3<f32> {
    let pixel = max(water.pixel_size, 0.25);
    let position = floor(world_position / pixel) * pixel;
    let direction_length = length(water.flow_direction);
    // A zero direction falls back to +X instead of producing NaNs.
    let flow = select(vec2<f32>(1.0, 0.0), water.flow_direction / max(direction_length, 0.0001), direction_length > 0.0001);
    let perpendicular = vec2<f32>(-flow.y, flow.x);
    let frequency = max(water.base_frequency, 0.0001);
    let flow_offset = flow * globals.time * water.flow_speed * frequency;
    let drift = perpendicular * globals.time * water.flow_speed * frequency * 0.25;
    let sharpness = max(water.ridge_sharpness, 0.1);
    let first = ridged_noise(position * frequency - flow_offset, sharpness);
    let second = ridged_noise(position * frequency * max(water.detail_multiplier, 1.0) - flow_offset * 1.35 + drift, sharpness);
    let disturbance = turbulence_at(position, flow, globals.time);
    let height = mix(mix(first, second, 0.45), disturbance.y, disturbance.x);
    let levels = max(water.color_levels, 1.0);
    let quantized = floor(height * levels) / levels;
    let deep = vec3<f32>(0.08, 0.32, 0.55);
    let shallow = vec3<f32>(0.18, 0.62, 0.82);
    let foam = vec3<f32>(0.75, 0.94, 0.98);
    let color = mix(deep, shallow, quantized);
    let highlight = max(step(0.95, height), step(0.25, disturbance.z));
    return mix(color, foam, highlight);
}

@fragment
fn fragment(in: MeshVertexOutput) -> @location(0) vec4<f32> {
    let ndc = vec4<f32>(
        ((in.position.x - view.viewport.x) / view.viewport.z) * 2.0 - 1.0,
        (1.0 - ((in.position.y - view.viewport.y) / view.viewport.w)) * 2.0 - 1.0,
        in.position.z,
        1.0
    );
    let world_pos_4 = view.world_from_clip * ndc;
    let world_position = world_pos_4.xy / world_pos_4.w;
    let color = process_fragment(in);
    let mask = floor(color.r);

    if water.enabled != 0u {
        // Keep the dual-grid shoreline artwork and alpha. Procedural water
        // replaces only the red overlay mask, including at river banks.
        return vec4<f32>(mix(color.rgb, water_surface(world_position), mask), color.a);
    }

    let raw_uv = fract(world_position * material.scale);
    let overlay_uv = vec2<f32>(raw_uv.x, 1.0 - raw_uv.y);
    let overlay_color = textureSample(overlay_texture, overlay_sampler, overlay_uv);
    let surface = mix(color, overlay_color, mask);
    if grass_recolor.w > 0.0 {
        // Recolor both the texture body and its edge artwork. Luminance keeps
        // the original pixel pattern, highlights and dark grass outlines.
        let luminance = dot(surface.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let recolored = clamp(grass_recolor.rgb * (luminance / 0.25), vec3<f32>(0.0), vec3<f32>(1.0));
        return vec4<f32>(mix(surface.rgb, recolored, grass_recolor.w), surface.a);
    }
    return surface;
}
