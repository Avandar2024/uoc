use bevy::{
    prelude::Image,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

#[derive(Debug, thiserror::Error)]
#[error("invalid RGBA8 mip chain")]
pub struct InvalidMipChain;

#[derive(Clone, Copy)]
pub enum TextureRole {
    Diffuse,
    NormalSpecular,
}

/// Build a single texture from consecutive RGBA8 levels, largest first.
pub fn material_rgba(
    role: TextureRole,
    width: u32,
    height: u32,
    levels: u32,
    data: Vec<u8>,
) -> Result<Image, InvalidMipChain> {
    if !(1..=8192).contains(&width)
        || !(1..=8192).contains(&height)
        || !(1..=width.max(height).ilog2() + 1).contains(&levels)
    {
        return Err(InvalidMipChain);
    }
    let expected: u32 = (0..levels)
        .map(|i| (width >> i).max(1) * (height >> i).max(1) * 4)
        .sum();
    if data.len() != expected as usize {
        return Err(InvalidMipChain);
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: width,
            height: height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        match role {
            TextureRole::Diffuse => TextureFormat::Rgba8UnormSrgb,
            TextureRole::NormalSpecular => TextureFormat::Rgba8Unorm,
        },
        Default::default(),
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(data);
    Ok(image)
}

#[test]
fn rectangular_mips_have_exact_lengths() {
    assert!(material_rgba(TextureRole::Diffuse, 4, 2, 3, vec![0; 44]).is_ok());
    assert!(material_rgba(TextureRole::Diffuse, 4, 2, 3, vec![0; 43]).is_err());
    assert!(material_rgba(TextureRole::Diffuse, 4, 2, 4, vec![0; 48]).is_err());
}
