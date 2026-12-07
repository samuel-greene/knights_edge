#import bevy_sprite::mesh2d_vertex_output::VertexOutput
#import bevy_sprite::mesh2d_view_bindings::globals

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> params: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var<uniform> atlas: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> source_uv: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var reflection_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var reflection_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var water_mask: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var<uniform> mask_rect: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    var uv = vec2<f32>(mesh.uv.x, 1.0 - mesh.uv.y);
    var depth = mesh.uv.y;
    let phase = globals.time * params.x + params.z;
    let masked = mask_rect.z > 0.0;
    if masked {
        // Compute the ripples in whole-sprite coordinates so they cross tile edges.
        uv = mix(source_uv.xy, source_uv.zw, uv);
        depth = 1.0 - uv.y;
        uv += params.y * vec2<f32>(sin(depth * 34.0 + phase),
            0.22 * sin(uv.x * 13.0 + depth * 21.0 + phase * 1.3));
    } else {
        uv.x = clamp(uv.x + sin(uv.y * 34.0 + phase) * params.y, 0.0, 1.0);
        uv = mix(source_uv.xy, source_uv.zw, uv);
    }

    let color = textureSample(reflection_texture, reflection_sampler, atlas.xy + uv * atlas.zw);
    if color.a < 0.05 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        discard;
    }
    if masked {
        // Sample the stationary mask at the destination pixel, just like the water surface.
        let pixel = min(mesh.uv * mask_rect.zw, mask_rect.zw - vec2<f32>(0.0001));
        let mask = textureLoad(water_mask, vec2<i32>(floor(mask_rect.xy + pixel)), 0);
        if floor(mask.r) == 0.0 || mask.a < 0.001 {
            discard;
        }
    }
    let depth_fade = 0.85 - depth * 0.55;
    return vec4<f32>(color.rgb * vec3<f32>(0.62, 0.78, 0.92), color.a * params.w * depth_fade);
}
