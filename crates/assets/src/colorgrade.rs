//! Installed RGB lookup strips. Keep code values intact, without sRGB decoding.
use crate::Error;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};

pub struct Lut {
    pub size: [u32; 3],
    pub rgba: Vec<u8>,
}

impl Lut {
    fn decode(image: image::RgbImage) -> Result<Self, Error> {
        let (width, n) = image.dimensions();
        if !(2..=256).contains(&n) || width % n != 0 || !(2..=256).contains(&(width / n)) {
            return Err(Error::Format("colorgrade LUT dimensions"));
        }
        let depth = width / n;
        let mut rgba = Vec::with_capacity((width * n * 4) as usize);
        // Horizontal blue slices. Each square stores red across and green down.
        // A 3D upload expects complete XY planes before advancing Z.
        for blue in 0..depth {
            for green in 0..n {
                let offset = ((green * width + blue * n) * 3) as usize;
                for rgb in image.as_raw()[offset..offset + 3 * n as usize].chunks_exact(3) {
                    rgba.extend_from_slice(rgb);
                    rgba.push(255);
                }
            }
        }
        Ok(Self {
            size: [n, n, depth],
            rgba,
        })
    }
}

#[derive(Deserialize)]
struct Environment {
    cg_terrain: String,
    cg_units: String,
}

pub struct Grades {
    pub terrain: String,
    pub units: String,
    pub tables: BTreeMap<String, Lut>,
}

impl Grades {
    pub fn load(map: &Path, environment: &str) -> Result<Option<Self>, Error> {
        let base = map.join("../../..");
        let dir = base.join("assets/standalone_textures/colorgrade");
        let path = base.join("config/env.yml");
        if !dir.try_exists()? || !path.try_exists()? {
            return Ok(None);
        }
        let mut profiles: BTreeMap<String, Environment> =
            serde_yaml_ng::from_str(&fs::read_to_string(path)?)?;
        let Some(env) = profiles.remove(environment) else {
            return Ok(None);
        };
        let mut tables = BTreeMap::new();
        for name in [
            env.cg_terrain.as_str(),
            env.cg_units.as_str(),
            "cg_fow",
            "cg_unplayable",
        ] {
            if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return Err(Error::Format("colorgrade texture name"));
            }
            let path = dir.join(format!("{name}.png"));
            if tables.contains_key(name) || !path.try_exists()? {
                continue;
            }
            let pixels = image::open(path)?.into_rgb8();
            tables.insert(name.to_owned(), Lut::decode(pixels)?);
        }
        Ok(Some(Self {
            terrain: env.cg_terrain,
            units: env.cg_units,
            tables,
        }))
    }
}
