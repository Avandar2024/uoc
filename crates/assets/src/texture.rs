//! CPU decoding for trusted, static Basis KTX2 material maps.
use crate::Error;
use basisu_c_sys::{
    TranscodeTargetFormat,
    extra::{
        BasisuTranscodeError, BasisuTranscoder, ChannelType, SupportedTextureCompression,
        basisu_transcoder_init,
    },
};
use std::{fs, path::Path};
#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error("KTX2 transcoding failed")]
    Decode(#[from] BasisuTranscodeError),
    #[error("expected a single 2D material map up to 8192 pixels per axis")]
    Layout,
}

#[derive(Clone, Copy)]
pub enum TextureRole {
    Diffuse,
    NormalSpecular,
    Noise,
}

#[derive(Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub rgba: Vec<u8>,
}

pub fn decode(bytes: &[u8], role: TextureRole) -> Result<Texture, TextureError> {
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
    Ok(Texture {
        width: info.width,
        height: info.height,
        levels: decoded.mip_level_count,
        rgba: decoded.data,
    })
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
// Legacy metadata still names DDS files. Prefer converted siblings, and
// never hide corrupt KTX2 data by silently loading an older texture.
pub fn texture_path(path: &Path) -> Result<std::path::PathBuf, Error> {
    let converted = path.with_extension("ktx2");
    Ok(if converted.try_exists()? {
        converted
    } else {
        path.to_owned()
    })
}

pub fn load(path: &Path, role: TextureRole) -> Result<Texture, Error> {
    if path.extension().is_some_and(|ext| ext == "ktx2") {
        return decode(&fs::read(path)?, role).map_err(|source| Error::Ktx {
            path: path.to_owned(),
            source,
        });
    }
    let pixels = image::open(path)?.into_rgba8();
    Ok(Texture {
        width: pixels.width(),
        height: pixels.height(),
        levels: 1,
        rgba: pixels.into_raw(),
    })
}
