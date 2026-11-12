#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import bevy_render::globals::Globals

// Bevy's global variables (includes time)
@group(0) @binding(1) var<uniform> globals: Globals;

// Our custom material bindings
@group(2) @binding(0) var<uniform> params: vec4<f32>; // x: speed, y: intensity, z: phase, w: alpha
@group(2) @binding(1) var base_color_texture: texture_2d<f32>;
@group(2) @binding(2) var base_color_sampler: sampler;
@group(2) @binding(3) var<uniform> hit_bend: f32;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    var uv = mesh.uv;

    // Bevy 2D UVs: (0.0, 0.0) is the top-left, (1.0, 1.0) is the bottom-right.
    // We want maximum sway at the top (uv.y == 0) and zero sway at the root (uv.y == 1).
    // Raising it to a power creates a natural curved bend instead of a stiff sheer.
    let sway_factor = pow(1.0 - uv.y, 2.0);

    let speed = params.x;
    let intensity = params.y;

    // Create a time-based wave. 
    // We add `world_position.x` and `world_position.y` to the phase so neighboring sprites sway at slightly different times.
    let time = globals.time * speed;
    let phase = mesh.world_position.x * 0.02 + mesh.world_position.y * 0.02 + params.z;
    
    // Calculate the wind offset
    let wind = sin(time + phase) * intensity;

    // Apply the offset to the X coordinate based on how close to the top we are
    uv.x -= (wind + hit_bend) * sway_factor;

    // Sample the texture with our distorted UVs
    let color = textureSample(base_color_texture, base_color_sampler, uv);

    // If the pixel is mostly transparent, throw it away completely
    if color.a < 0.05 {
        discard;
    }

    return vec4<f32>(color.rgb, color.a * params.w);
}
