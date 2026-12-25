//! Static placements and model variants for verified scenery packages.
use crate::{
    Error,
    map::MapAssets,
    model,
    texture::{Texture, TextureRole, load, texture_path},
};
use serde::Deserialize;
use std::{fs, path::PathBuf};
#[derive(Deserialize)]
pub struct Feature {
    pub name: String,
    pub position: [f64; 2],
    pub height: f32,
    pub angle: f32,
    pub scale: f32,
}
fn files(dir: PathBuf, ext: &str) -> Result<Vec<PathBuf>, Error> {
    let mut paths = fs::read_dir(dir)?
        .map(|f| f.map(|x| x.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.retain(|p| p.extension().is_some_and(|e| e == ext));
    paths.sort();
    Ok(paths)
}

pub struct Scenery<'a> {
    map: &'a MapAssets,
    assets: PathBuf,
}
impl<'a> Scenery<'a> {
    pub fn for_map(map: &'a MapAssets) -> Option<Self> {
        let winter_models = matches!(
            map.root().file_name().and_then(|name| name.to_str()),
            Some("ardennes" | "english_channel")
        );
        if map.weather() != "snow" || !winter_models {
            return None;
        }
        Some(Self {
            map,
            assets: map.root().join("../../../assets"),
        })
    }
    pub fn texture(&self, tree: bool) -> Result<Texture, Error> {
        let name = if tree {
            "atlases/trees_d/0001_0512.png"
        } else {
            "textures/model_d/city_ATLAS_d.dds"
        };
        load(
            &texture_path(&self.assets.join(name))?,
            TextureRole::Diffuse,
        )
    }
    pub fn geometry(&self, f: &Feature) -> Result<model::Geometry, Error> {
        let assets = &self.assets;
        if f.name.is_empty()
            || !f
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Error::Format("feature name"));
        }
        Ok(if f.name.starts_with("tree_") {
            let row = match f.name.as_str() {
                "tree_0003" => 0.,
                "tree_0010" => 0.5,
                _ => return Err(Error::Format("tree variant")),
            };
            model::tree(&assets.join(format!("models_t/{}_mesh.npz", f.name)), row)?
        } else {
            let variation = if f.name.contains("city_") {
                "_snow"
            } else {
                ""
            };
            model::part(
                &assets.join(format!("models/{}{variation}_mesh.npz", f.name)),
                0,
            )?
        })
    }
    pub fn features(&self) -> Result<Vec<Feature>, Error> {
        let root = self.map.root();
        let mut features = Vec::new();
        for folder in ["cities", "houses"] {
            for path in files(root.join("features").join(folder), "yml")? {
                for f in serde_yaml_ng::from_str::<Vec<Feature>>(&fs::read_to_string(path)?)? {
                    features.push(f);
                }
            }
        }
        for path in files(root.join("features/trees"), "csv")? {
            for line in fs::read_to_string(path)?.lines() {
                let mut cols = line.split(';').skip(1);
                let name = cols.next().ok_or(Error::Format("tree record"))?.to_owned();
                let mut value = || {
                    cols.next()
                        .and_then(|v| v.parse::<f64>().ok())
                        .ok_or(Error::Format("tree coordinate"))
                };
                features.push(Feature {
                    name,
                    position: [value()?, value()?],
                    height: value()? as f32,
                    angle: value()? as f32,
                    scale: value()? as f32,
                });
            }
        }

        Ok(features)
    }
}
