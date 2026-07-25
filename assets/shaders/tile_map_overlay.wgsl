#import bevy_ecs_tilemap::common::process_fragment
#import bevy_ecs_tilemap::vertex_output::MeshVertexOutput
#import bevy_sprite::mesh2d_view_bindings::view

struct GrassMaterial {
    scale: f32,
};

@group(3) @binding(0) var<uniform> material: GrassMaterial;
@group(3) @binding(1) var overlay_texture: texture_2d<f32>;
@group(3) @binding(2) var overlay_sampler: sampler;

@fragment
fn fragment(in: MeshVertexOutput) -> @location(0) vec4<f32> {
    // 1. Calculate the world position (equivalent to Godot's vertex calculation)
    let ndc = vec4(
        (in.position.x / view.viewport.z) * 2.0 - 1.0,
        (1.0 - (in.position.y / view.viewport.w)) * 2.0 - 1.0,
        in.position.z,
        1.0
    );
    let world_pos_4 = view.world_from_clip * ndc;
    let world_position = world_pos_4.xy / world_pos_4.w;

    // 2. Get the base tilemap COLOR
    let color = process_fragment(in);

    // 3. Only apply overlay_tex on the fully red parts of the original tiles
    let mix_amount = floor(color.r);

    // 4. Emulate 'repeat_enable' using fract() to wrap the UVs infinitely
    let raw_uv = fract(world_position * material.scale);
    let overlay_uv = vec2<f32>(raw_uv.x, 1.0 - raw_uv.y);
    
    // 5. Sample the overlay_tex
    let overlay_color = textureSample(overlay_texture, overlay_sampler, overlay_uv);

    // 6. Combine original color and overlay color together
    return mix(color, overlay_color, mix_amount);
}