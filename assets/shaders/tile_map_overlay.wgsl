#import bevy_ecs_tilemap::common::process_fragment
#import bevy_ecs_tilemap::vertex_output::MeshVertexOutput
#import bevy_sprite::mesh2d_view_bindings::{view, globals}

struct OverlayMaterial {
    scale: f32,
};

// Must match WaterSurfaceSettings in world_rendering.rs.
struct WaterSurfaceSettings {
    flow_origin: vec2<f32>,
    tile_size: f32,
    flow_speed: f32,
    base_frequency: f32,
    pixel_size: f32,
    ridge_sharpness: f32,
    detail_multiplier: f32,
    color_levels: f32,
    cycle_duration: f32,
    vertical_scale: f32,
    enabled: u32,
    shore_foam_width: f32,
    shore_foam_strength: f32,
    opacity: f32,
    padding: f32,
};

@group(3) @binding(0) var<uniform> material: OverlayMaterial;
@group(3) @binding(1) var overlay_texture: texture_2d<f32>;
@group(3) @binding(2) var overlay_sampler: sampler;
@group(3) @binding(3) var<uniform> water: WaterSurfaceSettings;
// RGB is the new grass palette in linear space; W is its strength (zero for other terrain).
@group(3) @binding(4) var<uniform> grass_recolor: vec4<f32>;
@group(3) @binding(5) var water_flow: texture_2d<f32>;

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let projected = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return -1.0 + 2.0 * fract(sin(projected) * 43758.5453123);
}

// World units per noise cell; larger values make broader patches.
const TERRAIN_NOISE_SCALE: f32 = 32.0;
// Subtle relative color variation. Set both strengths to zero to disable.
const TERRAIN_BRIGHTNESS_VARIATION: f32 = 0.10;
const TERRAIN_TINT_VARIATION: f32 = 0.025;

fn terrain_color_variation(projected_position: vec2<f32>) -> vec3<f32> {
    let projection = vec2<f32>(1.0, max(water.vertical_scale, 0.001));
    // Each 16x16 tile spans 16 physical world units: sample at texel centers
    // before projection so noise pixels match the artwork in either view mode.
    let pixel_position = floor(projected_position / projection) + vec2<f32>(0.5);
    let position = pixel_position / max(TERRAIN_NOISE_SCALE, 0.001);
    let brightness_noise = perlin_noise(position + vec2<f32>(17.13, 83.71));
    let tint_noise = perlin_noise(position + vec2<f32>(59.27, 11.43));
    // Normalize the centered Perlin range before applying the color strengths.
    let brightness = clamp((brightness_noise - 0.5) * 4.0, -1.0, 1.0) * TERRAIN_BRIGHTNESS_VARIATION;
    let tint = clamp((tint_noise - 0.5) * 4.0, -1.0, 1.0) * TERRAIN_TINT_VARIATION;
    return vec3<f32>(1.0 + brightness) + vec3<f32>(tint, 0.0, -tint);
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

// Shared corner velocities, bilinearly interpolated across each physical tile.
fn sample_flow(position: vec2<f32>) -> vec2<f32> {
    let grid = position / max(water.tile_size, 0.001) - water.flow_origin;
    let cell = vec2<i32>(floor(grid));
    let t = fract(grid);
    let last = vec2<i32>(textureDimensions(water_flow)) - vec2<i32>(1);
    let bl = textureLoad(water_flow, clamp(cell, vec2<i32>(0), last), 0).rg;
    let br = textureLoad(water_flow, clamp(cell + vec2<i32>(1, 0), vec2<i32>(0), last), 0).rg;
    let tl = textureLoad(water_flow, clamp(cell + vec2<i32>(0, 1), vec2<i32>(0), last), 0).rg;
    let tr = textureLoad(water_flow, clamp(cell + vec2<i32>(1, 1), vec2<i32>(0), last), 0).rg;
    return mix(mix(bl, br, t.x), mix(tl, tr, t.x), t.y);
}

fn decode_water_tile(tile_data: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(tile_data.x, select(0.0, 1.0, tile_data.y < 0.0), abs(tile_data.y));
}

// Decode before interpolation to blend coverage and brightness independently.
fn sample_water_tiles(position: vec2<f32>) -> vec3<f32> {
    let grid = position / max(water.tile_size, 0.001) - water.flow_origin - vec2<f32>(0.5);
    let cell = vec2<i32>(floor(grid));
    let t = fract(grid);
    let last = vec2<i32>(textureDimensions(water_flow)) - vec2<i32>(1);
    let bl = decode_water_tile(textureLoad(water_flow, clamp(cell, vec2<i32>(0), last), 0).ba);
    let br = decode_water_tile(textureLoad(water_flow, clamp(cell + vec2<i32>(1, 0), vec2<i32>(0), last), 0).ba);
    let tl = decode_water_tile(textureLoad(water_flow, clamp(cell + vec2<i32>(0, 1), vec2<i32>(0), last), 0).ba);
    let tr = decode_water_tile(textureLoad(water_flow, clamp(cell + vec2<i32>(1, 1), vec2<i32>(0), last), 0).ba);
    return mix(mix(bl, br, t.x), mix(tl, tr, t.x), t.y);
}

fn shoreline_foam(position: vec2<f32>, wetness: f32) -> f32 {
    let width = clamp(water.shore_foam_width, 0.0, water.tile_size * 0.3);
    if width <= 0.0 { return 0.0; }
    let distance = max((wetness - 0.5) * water.tile_size, 0.0);
    // Small, continuous waves animate the foam band without introducing
    // isolated disturbance points or marking internal water-tile boundaries.
    let phase = fract(globals.time / max(water.cycle_duration, 0.001)) * 6.2831853;
    let noise = perlin_noise(position * 0.12 + vec2<f32>(cos(phase), sin(phase)) * 1.5);
    let pulse = sin((position.x + position.y) * 0.35 - phase);
    let edge = distance + ((noise * 2.0 - 1.0) * 0.2 + pulse * 0.1) * width;
    return (1.0 - smoothstep(0.0, width, edge)) * clamp(water.shore_foam_strength, 0.0, 1.0);
}

fn sample_water(position: vec2<f32>, velocity: vec2<f32>, elapsed: f32) -> f32 {
    let displacement = velocity * elapsed * water.flow_speed;
    let perpendicular = vec2<f32>(-velocity.y, velocity.x);
    let first_position = position - displacement;
    let second_position = position - displacement * 1.35
        + perpendicular * elapsed * water.flow_speed * 0.25;
    let frequency = max(water.base_frequency, 0.0001);
    let sharpness = max(water.ridge_sharpness, 0.1);
    let first = ridged_noise(first_position * frequency, sharpness);
    let second = ridged_noise(second_position * frequency * max(water.detail_multiplier, 1.0), sharpness);
    return mix(first, second, 0.45);
}

struct WaterAppearance {
    color: vec3<f32>,
    shoreline: f32,
    painted: f32,
    brightness: f32,
};

fn water_surface(projected_position: vec2<f32>) -> WaterAppearance {
    // Snap in render-world space to keep pixel blocks square, including F4.
    // Flow vectors belong to the physical tile grid, so undo its projection
    // for lookup and project the resulting velocity back for advection.
    let projection = vec2<f32>(1.0, max(water.vertical_scale, 0.001));
    let pixel = max(water.pixel_size, 0.25);
    let position = (floor(projected_position / pixel) + vec2<f32>(0.5)) * pixel;
    let velocity = sample_flow(position / projection) * projection;
    let cycle = max(water.cycle_duration, 0.001);
    let phase_a = fract(globals.time / cycle);
    let phase_b = fract(phase_a + 0.5);
    let water_a = sample_water(position, velocity, phase_a * cycle);
    let water_b = sample_water(position, velocity, phase_b * cycle);
    let blend = 1.0 - abs(phase_a * 2.0 - 1.0);
    let height = mix(water_b, water_a, blend);
    let levels = max(water.color_levels, 1.0);
    let quantized = floor(height * levels) / levels;
    let color = mix(vec3<f32>(0.08, 0.32, 0.55), vec3<f32>(0.18, 0.62, 0.82), quantized);
    let foam = smoothstep(0.86, 0.96, height);
    let surface = mix(color, vec3<f32>(0.90, 0.97, 1.0), foam);
    let samples = sample_water_tiles(position / projection);
    let brightness = select(1.0, samples.z / max(samples.x, 0.0001), samples.x > 0.0001);
    return WaterAppearance(surface, shoreline_foam(position / projection, samples.x), samples.y, brightness);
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
        // Paint foam across the shoreline artwork too, keeping its alpha so
        // white water stays clipped to the existing dual-grid shore shape.
        let surface = water_surface(world_position);
        let body = mix(color.rgb, surface.color, mask) * surface.brightness;
        let base_opacity = clamp(water.opacity, 0.0, 1.0);
        let water_opacity = mix(base_opacity, min(base_opacity, 0.30), surface.painted);
        let opacity = mix(water_opacity, 1.0, surface.shoreline);
        return vec4<f32>(mix(body, vec3<f32>(0.96, 0.99, 1.0), surface.shoreline), color.a * opacity);
    }

    let raw_uv = fract(world_position * material.scale);
    let overlay_uv = vec2<f32>(raw_uv.x, 1.0 - raw_uv.y);
    let overlay_color = textureSample(overlay_texture, overlay_sampler, overlay_uv);
    var surface = mix(color, overlay_color, mask);
    if grass_recolor.w > 0.0 {
        // Recolor both the texture body and its edge artwork. Luminance keeps
        // the original pixel pattern, highlights and dark grass outlines.
        let luminance = dot(surface.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let recolored = clamp(grass_recolor.rgb * (luminance / 0.25), vec3<f32>(0.0), vec3<f32>(1.0));
        surface = vec4<f32>(mix(surface.rgb, recolored, grass_recolor.w), surface.a);
    }
    return vec4<f32>(clamp(surface.rgb * terrain_color_variation(world_position), vec3<f32>(0.0), vec3<f32>(1.0)), surface.a);
}
