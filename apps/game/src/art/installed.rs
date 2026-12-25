//! Installed YAML metadata, NPZ geometry and KTX2 or DDS diffuse adapter.
use super::{Error, FigureAsset, FigureSource, model};
use bevy::prelude::*;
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
#[derive(Deserialize)]
struct Constants {
    units: Units,
}
#[derive(Deserialize)]
struct Units {
    soldier_formation_scale: f32,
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
    pub fn open(map_root: &Path, scenario: &Path) -> Result<Self, Error> {
        let base = map_root.join("../../..");
        let package = match scenario.strip_prefix("_packages") {
            Ok(rel) => {
                let Some(std::path::Component::Normal(name)) = rel.components().next() else {
                    return Err(Error::Format("scenario package"));
                };
                base.join("..").join(name).join("assets")
            }
            Err(_) => base.join("assets"),
        };
        let constants: Constants =
            serde_yaml_ng::from_str(&fs::read_to_string(base.join("config/constants.yml"))?)?;
        let labels = fs::read_to_string(base.join("localization/eng/entities.yml"))?;
        #[derive(Deserialize)]
        struct Map {
            hexmap: Hex,
        }
        #[derive(Deserialize)]
        struct Hex {
            radius: f32,
        }
        let pitch = serde_yaml_ng::from_str::<Map>(&fs::read_to_string(map_root.join("map.yml"))?)?
            .hexmap
            .radius
            * 3f32.sqrt();
        let spacing = constants.units.soldier_formation_scale;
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
impl FigureSource for Installed {
    fn load(&self, tag: &str) -> Result<Option<FigureAsset>, Error> {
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
        let texture = super::texture_path(&texture)?;
        if !path.try_exists()? || !texture.try_exists()? {
            return Ok(None);
        }
        let mut mesh = model::part(&path, 0)?;
        for i in 1..meta.meshes.len() {
            mesh.merge(&model::part(&path, i)?)
                .map_err(|_| Error::Format("incompatible model parts"))?;
        }
        let image = super::diffuse(&texture)?;
        // engine/gl/decompiled_model.py:114–134 selects a separate model_ns map.
        let normal_specular = match meta.materials[0].ns_map.as_deref() {
            Some(name) if !name.is_empty() => {
                let path =
                    super::texture_path(&package.join("textures/model_ns").join(leaf(name)?))?;
                if path.try_exists()? {
                    mesh.generate_tangents()
                        .map_err(|_| Error::Format("unit tangent basis"))?;
                    Some(super::texture(
                        &path,
                        uoc_rendering::texture::TextureRole::NormalSpecular,
                    )?)
                } else {
                    warn!("Missing normal/specular map for {tag}");
                    None
                }
            }
            _ => None,
        };
        let p = meta.properties;
        if !p.scale.is_finite()
            || p.scale <= 0.
            || !p.rotation.is_finite()
            || !Vec3::from(p.offset).is_finite()
        {
            return Err(Error::Format("unit transform"));
        }
        // Source: common/decompiled_unit_object.py:30–37,97–105. Static
        // diagnostic facing only; the observation does not publish heading.
        let foot = matches!(unit.movement.as_str(), "infantry" | "ski" | "mountain");
        let groups: &[(f32, f32)] = if foot {
            &[(0., 0.), (120., -20.), (240., 20.)]
        } else {
            &[(0., 0.)]
        };

        let yaw = -0.78f32;
        let poses = groups
            .iter()
            .map(|&(angle, facing)| {
                let a = yaw + angle.to_radians();
                let off = if foot {
                    Vec3::new(a.sin(), 0., a.cos()) * spacing
                } else {
                    Vec3::ZERO
                };
                Transform::from_translation((off + Vec3::from(p.offset)) / pitch)
                    .with_rotation(Quat::from_rotation_y(
                        yaw + (p.rotation + facing).to_radians(),
                    ))
                    .with_scale(Vec3::splat(p.scale / pitch))
            })
            .collect();
        Ok(Some(FigureAsset {
            name,
            mesh,
            diffuse: Some(image),
            normal_specular,
            material: StandardMaterial {
                perceptual_roughness: 0.78,
                ..default()
            },
            poses,
        }))
    }
}
