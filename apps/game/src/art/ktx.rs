//! CPU decoding for trusted, static Basis KTX2 material maps.
use basisu_c_sys::{
    TranscodeTargetFormat,
    extra::{
        BasisuTranscodeError, BasisuTranscoder, ChannelType, SupportedTextureCompression,
        basisu_transcoder_init,
    },
};
use bevy::prelude::Image;
#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error("KTX2 transcoding failed")]
    Decode(#[from] BasisuTranscodeError),
    #[error("expected a single 2D material map up to 8192 pixels per axis")]
    Layout,
    #[error(transparent)]
    Pixels(#[from] uoc_rendering::texture::InvalidMipChain),
}

use uoc_rendering::texture::TextureRole;
pub fn decode(bytes: &[u8], role: TextureRole) -> Result<Image, TextureError> {
    basisu_transcoder_init();
    let decoder = BasisuTranscoder::new(
        bytes,
        SupportedTextureCompression::empty(),
        ChannelType::Auto,
    )?;
    let info = decoder.get_info();
    if info.faces != 1
        || info.layers > 1
        || !(1..=8192).contains(&info.width)
        || !(1..=8192).contains(&info.height)
    {
        return Err(TextureError::Layout);
    }
    let decoded = decoder.transcode(
        Some(TranscodeTargetFormat::RGBA32),
        Some(matches!(role, TextureRole::Diffuse)),
    )?;
    Ok(uoc_rendering::texture::material_rgba(
        role,
        info.width,
        info.height,
        decoded.mip_level_count,
        decoded.data,
    )?)
}

#[test]
fn invalid_container_preserves_decoder_error() {
    use std::error::Error;
    assert!(
        decode(b"invalid", TextureRole::Diffuse)
            .unwrap_err()
            .source()
            .is_some()
    );
}
