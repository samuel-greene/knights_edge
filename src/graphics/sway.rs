use bevy::sprite_render::AlphaMode2d;
use bevy::{prelude::*, render::render_resource::AsBindGroup, shader::ShaderRef, sprite_render::Material2d};

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct GrassSwayMaterial {
    // We pack speed and intensity into the X and Y components of a Vec4
    #[uniform(0)]
    pub params: Vec4, 
    
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
}

impl Material2d for GrassSwayMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/grass_sway.wgsl".into()
    }
    
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Mask(0.05)
    }
}