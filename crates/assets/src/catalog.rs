//! Installed YAML metadata, NPZ geometry and KTX2 or DDS diffuse adapter.
use crate::{
    Error, model,
    texture::{self, Texture, TextureRole},
};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Deserialize)]
struct UnitType {
    movement: String,
    name_brief: String,
}
#[derive(Deserialize)]
struct Metadata {
    file: String,
    meshes: Vec<Part>,
    materials: Vec<MaterialMap>,
    properties: Properties,
}
#[derive(Deserialize)]
struct Part {
    material: usize,
}
#[derive(Deserialize)]
struct MaterialMap {
    diffuse_map: String,
    ns_map: Option<String>,
}
#[derive(Deserialize)]
struct Properties {
    scale: f32,
    offset: [f32; 3],
    rotation: f32,
}
fn leaf(name: &str) -> Result<&str, Error> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return Err(Error::Format("model reference"));
    }
    Ok(name)
}

pub struct Installed {
    base: PathBuf,
    package: PathBuf,
    labels: String,
    spacing: f32,
    pitch: f32,
}
impl Installed {
    /// Use the selected scenario package, never an unrelated installed DLC.
    pub fn open(map: &crate::map::MapAssets, scenario: &Path) -> Result<Self, Error> {
        let base = map.root().join("../../..");
        let package = match scenario.strip_prefix("_packages") {
            Ok(rel) => {
                let Some(std::path::Component::Normal(name)) = rel.components().next() else {
                    return Err(Error::Format("scenario package"));
                };
                base.join("..").join(name).join("assets")
            }
            Err(_) => base.join("assets"),
        };
        let labels = fs::read_to_string(base.join("localization/eng/entities.yml"))?;
        let pitch = map.pitch();
        let spacing = map.formation_spacing();
        if !pitch.is_finite() || pitch <= 0. || !spacing.is_finite() || spacing < 0. {
            return Err(Error::Format("formation spacing"));
        }
        Ok(Self {
            base,
            package,
            labels,
            spacing,
            pitch,
        })
    }
}
pub struct Figure {
    pub name: String,
    pub parts: Vec<model::Geometry>,
    pub diffuse: Texture,
    pub normal_specular: Option<Texture>,
    pub scale: f32,
    pub rotation: f32,
    pub offset: [f32; 3],
    pub foot: bool,
    pub pitch: f32,
    pub spacing: f32,
}
impl Installed {
    pub fn figure(&self, tag: &str) -> Result<Option<Figure>, Error> {
        let Self {
            base,
            package,
            labels,
            ..
        } = self;
        let (pitch, spacing) = (self.pitch, self.spacing);
        let tag = leaf(tag)?;
        let meta_path = package.join(format!("models/{tag}_meta.yml"));
        if !meta_path.try_exists()? {
            return Ok(None);
        }
        let meta: Metadata = serde_yaml_ng::from_str(&fs::read_to_string(meta_path)?)?;
        let unit: UnitType = serde_yaml_ng::from_str(&fs::read_to_string(
            base.join(format!("data/entity_types/unit_types/{tag}.yml")),
        )?)?;
        let key = format!("{}:", unit.name_brief);
        let name = labels
            .lines()
            .find_map(|s| s.strip_prefix(&key))
            .map(serde_yaml_ng::from_str::<String>)
            .transpose()?
            .unwrap_or_else(|| tag.to_owned());
        // The St. Vith tank has two parts (turret and body) sharing material 0.
        if meta.meshes.is_empty()
            || meta.meshes.iter().any(|part| part.material != 0)
            || meta.materials.len() != 1
        {
            return Ok(None);
        }
        if meta.materials[0].diffuse_map.contains("placeholder") {
            return Ok(None);
        }
        let path = package.join("models").join(leaf(&meta.file)?);
        let texture = package
            .join("textures/model_d")
            .join(leaf(&meta.materials[0].diffuse_map)?);
        let texture = texture::texture_path(&texture)?;
        if !path.try_exists()? || !texture.try_exists()? {
            return Ok(None);
        }
        let parts = (0..meta.meshes.len())
            .map(|i| model::part(&path, i))
            .collect::<Result<Vec<_>, _>>()?;
        let diffuse = texture::load(&texture, TextureRole::Diffuse)?;
        let normal_specular = match meta.materials[0].ns_map.as_deref() {
            Some(name) if !name.is_empty() => {
                let path =
                    texture::texture_path(&package.join("textures/model_ns").join(leaf(name)?))?;
                if path.try_exists()? {
                    Some(texture::load(&path, TextureRole::NormalSpecular)?)
                } else {
                    None
                }
            }
            _ => None,
        };
        let p = meta.properties;
        if !p.scale.is_finite()
            || p.scale <= 0.
            || !p.rotation.is_finite()
            || !p.offset.iter().all(|x| x.is_finite())
        {
            return Err(Error::Format("unit transform"));
        }

        let foot = matches!(unit.movement.as_str(), "infantry" | "ski" | "mountain");
        Ok(Some(Figure {
            name,
            parts,
            diffuse,
            normal_specular,
            scale: p.scale,
            rotation: p.rotation,
            offset: p.offset,
            foot,
            pitch,
            spacing,
        }))
    }
}
