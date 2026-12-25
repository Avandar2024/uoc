//! Trusted map metadata shared by elevation, surface and scenery adapters.
use crate::{
    Error,
    texture::{Texture, TextureRole, load, texture_path},
};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use uoc_numerics::{
    legacy_height::{HeightError, HeightTiles},
    terrain_raster::GroundRaster,
};

#[derive(Deserialize)]
struct Map {
    hexmap: Grid,
    tile_size: f64,
}

#[derive(Deserialize)]
struct Grid {
    size: [usize; 2],
    radius: f64,
}

#[derive(Deserialize)]
struct Units {
    soldier_formation_scale: f32,
}

#[derive(Deserialize)]
struct Water {
    normal_map_scale1: f32,
    normal_map_scale2: f32,
    flow_velocity1: [f32; 2],
    flow_velocity2: [f32; 2],
}

pub struct WaterLayer {
    pub normal: Texture,
    pub scale_per_pitch: f32,
    pub velocity: [f32; 2],
}

#[derive(Deserialize)]
struct Constants {
    water: Option<Water>,
    units: Units,
    terrain: Catalog,
    tile: Tile,
}

#[derive(Deserialize)]
struct Catalog {
    ground_types: Vec<String>,
    weather_types: Vec<String>,
}

#[derive(Deserialize)]
struct Tile {
    size: f64,
    height: f64,
    water_height: Option<f32>,
    heightmap_sizes: Vec<usize>,
    texture_sizes: Vec<usize>,
    texture_offsets: Vec<usize>,
    ground_color_map_scale: f32,
    ground_noise_ws_size: Option<[f32; 2]>,
}

pub struct MapAssets {
    pub(crate) root: PathBuf,
    pub radius: f64,
    pub size: [usize; 2],
    pub ground_scale: f32,
    config: Constants,
    weather: String,
    ground: Option<GroundRaster>,
}
impl MapAssets {
    pub fn open(root: &Path, weather: &str) -> Result<Self, Error> {
        let map: Map = serde_yaml_ng::from_str(&fs::read_to_string(root.join("map.yml"))?)?;
        let config: Constants = serde_yaml_ng::from_str(&fs::read_to_string(
            root.join("../../../config/constants.yml"),
        )?)?;
        let radius = map.hexmap.radius;
        let size = map.hexmap.size;
        let ground_scale = config.tile.ground_color_map_scale / map.tile_size as f32;
        if config.tile.size != map.tile_size
            || !radius.is_finite()
            || radius <= 0.
            || !ground_scale.is_finite()
            || ground_scale <= 0.
            || !config.terrain.weather_types.iter().any(|w| w == weather)
            || !weather.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err(Error::Format("map or ground configuration"));
        }
        let path = root.join("game_data/ground.npz");
        let ground = if path.try_exists()? {
            Some(GroundRaster::read_npz(fs::File::open(path)?, size)?)
        } else {
            None
        };
        Ok(Self {
            root: root.to_owned(),
            radius,
            size,
            ground_scale,
            config,
            weather: weather.to_owned(),
            ground,
        })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn pitch(&self) -> f32 {
        self.radius as f32 * 3f32.sqrt()
    }
    pub(crate) fn formation_spacing(&self) -> f32 {
        self.config.units.soldier_formation_scale
    }
    pub fn weather(&self) -> &str {
        &self.weather
    }
    /// The relief normalizes map elevations by the hex row pitch.
    pub fn water_level(&self) -> Option<f32> {
        let level = self.config.tile.water_height? / self.pitch();
        (level.is_finite() && level > 0.).then_some(level)
    }
    pub fn water_layers(&self) -> Result<Option<[WaterLayer; 2]>, Error> {
        let Some(w) = &self.config.water else {
            return Ok(None);
        };
        let dir = self
            .root
            .join("../../../assets/standalone_textures/water_n");
        let first = texture_path(&dir.join("water_n_0001.png"))?;
        let second = texture_path(&dir.join("water_n_0002.png"))?;
        if !first.try_exists()? || !second.try_exists()? {
            return Ok(None);
        }
        let layer = |path: &Path, scale: f32, velocity: [f32; 2]| {
            let scale_per_pitch = scale * self.pitch() / self.config.tile.size as f32;
            if !scale_per_pitch.is_finite()
                || scale_per_pitch <= 0.
                || !velocity.into_iter().all(f32::is_finite)
            {
                return Err(Error::Format("water normal parameters"));
            }
            Ok(WaterLayer {
                normal: load(path, TextureRole::NormalSpecular)?,
                scale_per_pitch,
                velocity,
            })
        };
        Ok(Some([
            layer(&first, w.normal_map_scale1, w.flow_velocity1)?,
            layer(&second, w.normal_map_scale2, w.flow_velocity2)?,
        ]))
    }
    pub fn heights(&self) -> Result<HeightTiles, Error> {
        let t = &self.config.tile;
        Ok(HeightTiles::new(
            self.root.join("__cache/tiles"),
            t.size,
            t.height,
            *t.texture_sizes.first().ok_or(HeightError::Invalid)?,
            *t.texture_offsets.first().ok_or(HeightError::Invalid)?,
            *t.heightmap_sizes.first().ok_or(HeightError::Invalid)?,
        )?)
    }
    pub fn ground_index(&self, [u, v]: [i32; 2]) -> Result<Option<u8>, Error> {
        Ok(self
            .ground
            .as_ref()
            .map(|r| r.index_at(u as usize, v as usize))
            .transpose()?)
    }
    fn ground_name(&self, index: u8) -> Result<&str, Error> {
        let name = self
            .config
            .terrain
            .ground_types
            .get(usize::from(index))
            .ok_or(Error::Format("ground material index"))?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(Error::Format("ground material name"));
        }
        Ok(name)
    }

    pub fn ground_noise(&self) -> Result<Option<(Texture, [f32; 2])>, Error> {
        let Some(size) = self.config.tile.ground_noise_ws_size else {
            return Ok(None);
        };
        let scale = size.map(|axis| 1.0 / (self.ground_scale * axis));
        if scale.iter().any(|v| !v.is_finite() || *v <= 0.) {
            return Err(Error::Format("ground noise scale"));
        }
        let path = texture_path(
            &self
                .root
                .join("../../../assets/standalone_textures/ground_noise/ground_noise.png"),
        )?;
        if !path.try_exists()? {
            return Ok(None);
        }
        Ok(Some((load(&path, TextureRole::Noise)?, scale)))
    }

    /// Use the smaller level-two file for exposed soil under snow or mud.
    pub fn dry_underlay(&self, index: u8) -> Result<Option<Texture>, Error> {
        if !matches!(self.weather(), "snow" | "mud") {
            return Ok(None);
        }
        let name = self.ground_name(index)?;
        let directory = self.root.join("../../../assets/textures/ground_d");
        let path = texture_path(&directory.join(format!("{name}_dry_d_02.dds")))?;
        if !path.try_exists()? {
            return Ok(None);
        }
        Ok(Some(load(&path, TextureRole::Diffuse)?))
    }

    pub fn ground_texture(&self, index: u8) -> Result<Option<Texture>, Error> {
        let name = self.ground_name(index)?;
        let directory = self.root.join("../../../assets/textures/ground_d");
        let weather = &self.weather;
        for stem in [format!("{name}_{weather}"), name.to_owned()] {
            let path = texture_path(&directory.join(format!("{stem}_d_00.dds")))?;
            if !path.try_exists()? {
                continue;
            }

            return Ok(Some(load(&path, TextureRole::Diffuse)?));
        }
        Ok(None)
    }
}
