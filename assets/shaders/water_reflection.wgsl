#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import bevy_render::globals::Globals

@group(0) @binding(1) var<uniform> globals: Globals;

@group(2) @binding(0) var<uniform> params: vec4<f32>;
@group(2) @binding(1) var<uniform> atlas: vec4<f32>;
@group(2) @binding(2) var<uniform> source_uv: vec4<f32>;
@group(2) @binding(3) var reflection_texture: texture_2d<f32>;
@group(2) @binding(4) var reflection_sampler: sampler;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    // Flip vertically, then add small bands of horizontal movement like ripples.
    var uv = vec2<f32>(mesh.uv.x, 1.0 - mesh.uv.y);
    let wave = sin(uv.y * 34.0 + globals.time * params.x + params.z) * params.y;
    uv.x = clamp(uv.x + wave, 0.0, 1.0);
    uv = source_uv.xy + uv * (source_uv.zw - source_uv.xy);
    uv = atlas.xy + uv * atlas.zw;

    let color = textureSample(reflection_texture, reflection_sampler, uv);
    if color.a < 0.05 {
        discard;
    }

    // The reflection dissolves as it extends away from the water line.
    let depth_fade = 0.85 - mesh.uv.y * 0.55;
    return vec4<f32>(color.rgb * vec3<f32>(0.62, 0.78, 0.92), color.a * params.w * depth_fade);
}
