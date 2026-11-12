use bevy::sprite_render::AlphaMode2d;
use bevy::{
    prelude::*, render::render_resource::AsBindGroup, shader::ShaderRef, sprite_render::Material2d,
};

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct GrassSwayMaterial {
    // X/Y are speed/intensity; Z is a per-instance phase offset.
    // The W component (alpha_override) is used for fade effects.
    #[uniform(0)]
    pub params: Vec4,

    /// Temporary bend from an impact, added to the normal wind sway.
    #[uniform(3)]
    pub hit_bend: f32,

    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
}

impl Material2d for GrassSwayMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/grass_sway.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
