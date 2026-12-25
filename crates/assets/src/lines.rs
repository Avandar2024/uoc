//! Read static map strokes and retain only the referenced atlas strips.
use crate::{
    Error,
    texture::{TextureRole, load, texture_path},
};
use image::RgbaImage;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, path::Path};
use uoc_numerics::vector_raster::display_line;

#[derive(Deserialize, Default)]
struct MapLayers {
    #[serde(default)]
    line_types: BTreeMap<String, LayerOrder>,
    #[serde(default)]
    z_levels: BTreeMap<String, i32>,
}

#[derive(Deserialize)]
struct LayerOrder {
    z_level: Option<String>,
}

#[derive(Deserialize)]
struct Layer {
    attributes: Defaults,
    lines: Vec<Line>,
}
#[derive(Deserialize)]
struct Defaults {
    #[serde(default)]
    default_line_feature: BTreeMap<String, String>,
    #[serde(flatten)]
    style: Style,
}
#[derive(Deserialize, Default)]
struct Style {
    line_feature: Option<String>,
    subtype: Option<String>,
}
#[derive(Deserialize)]
struct Line {
    points: String,
    #[serde(default)]
    attributes: Style,
    #[serde(default)]
    parts: Vec<Part>,
}
#[derive(Deserialize)]
struct Part {
    start: usize,
    end: usize,
    attributes: Style,
}

impl Defaults {
    // tools/map/decompiled_map_line.py:143–169, decompiled_line_parts.py:15–25
    fn feature<'a>(&'a self, line: &'a Line, edge: usize) -> Option<&'a str> {
        let part = line.parts.iter().find(|p| {
            if p.start < p.end {
                (p.start..p.end).contains(&edge)
            } else {
                edge >= p.start || edge < p.end
            }
        });
        part.map(|p| &p.attributes)
            .into_iter()
            .chain([&line.attributes, &self.style])
            .find_map(|style| {
                style
                    .line_feature
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        self.default_line_feature
                            .get(style.subtype.as_ref()?)
                            .map(String::as_str)
                    })
            })
            .or_else(|| self.default_line_feature.get("default").map(String::as_str))
    }
}

#[derive(Deserialize)]
struct Metadata {
    subtype: Option<String>,
    linear_decal: Decal,
}
#[derive(Deserialize)]
struct Decal {
    name: String,
    size: [f32; 2],
}
#[derive(Deserialize)]
struct Atlas {
    bins: Vec<Bin>,
}
#[derive(Deserialize)]
struct Bin {
    name: String,
}
#[derive(Deserialize)]
struct Rect {
    u: u32,
    v: u32,
    w: u32,
    h: u32,
    rotated: bool,
}

/// Stable map layer order followed by the feature within that layer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StyleKey {
    pub layer_order: usize,
    pub feature: String,
}

pub struct Stroke {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub distance: f32,
    pub feature: StyleKey,
    pub line: usize,
}
pub struct Strip {
    pub water: bool,
    pub size: [f32; 2],
    pub image: RgbaImage,
}

#[derive(Default)]
pub struct Lines {
    pub strokes: Vec<Stroke>,
    pub strips: BTreeMap<StyleKey, Strip>,
}

fn valid_identifier(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// Point files may use geographic names such as "daugava (zapadnaya dvina)".
// Preserve the exact stem, including spaces and zero-padded numeric IDs.
fn valid_point_stem(name: &str) -> bool {
    !name.trim().is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_ -()".contains(&b))
}

impl Lines {
    pub fn load(root: &Path) -> Result<Self, Error> {
        let assets = root.join("../../../assets");
        // Stable sorting keeps rail above roads when both use the same z level.
        let mut layers = ["rivers", "roads", "rail"];
        let mut result = Self::default();
        let mut needed = BTreeMap::new();
        let mut line_id = 0;

        let order = root.join("assets.yml");
        if order.try_exists()? {
            let config: MapLayers = serde_yaml_ng::from_str(&fs::read_to_string(order)?)?;
            layers.sort_by_key(|layer| {
                config
                    .line_types
                    .get(*layer)
                    .and_then(|meta| meta.z_level.as_ref())
                    .and_then(|name| config.z_levels.get(name))
                    .copied()
                    .unwrap_or_default()
            });
        }
        for (layer_order, layer) in layers.into_iter().enumerate() {
            let path = root.join(format!("lines/{layer}.yml"));
            if !path.try_exists()? {
                continue;
            }
            let data: Layer = serde_yaml_ng::from_str(&fs::read_to_string(path)?)?;
            for (index, line) in data.lines.into_iter().enumerate() {
                line_id += 1;
                if !valid_point_stem(&line.points) {
                    return Err(Error::LineReference {
                        layer,
                        entry: index + 1,
                    });
                }
                let path = root.join(format!("lines/{layer}/{}.npy", line.points));
                let points = display_line(&fs::read(path)?).map_err(|source| Error::Vector {
                    layer,
                    stem: line.points.clone(),
                    source,
                })?;
                let mut distance = 0.;
                for (edge, pair) in points.windows(2).enumerate() {
                    let a = pair[0];
                    let b = pair[1];
                    let length = (a[0] - b[0]).hypot(a[1] - b[1]);
                    if length <= f32::EPSILON {
                        continue;
                    }
                    if !length.is_finite() {
                        return Err(Error::Format("map line length"));
                    }
                    if let Some(feature) = data.attributes.feature(&line, edge) {
                        if !valid_identifier(feature) {
                            return Err(Error::Format("map line feature"));
                        }
                        let key = StyleKey {
                            layer_order,
                            feature: feature.to_owned(),
                        };
                        needed.insert(key.clone(), layer);
                        result.strokes.push(Stroke {
                            a,
                            b,
                            distance,
                            feature: key,
                            line: line_id,
                        });
                    }
                    distance += length;
                }
            }
        }
        if needed.is_empty() {
            return Ok(result);
        }
        let dir = assets.join("atlases/decals_d");
        let manifest = dir.join("decals_d.yml");
        if !manifest.try_exists()? {
            return Ok(Self::default());
        }
        let atlas: Atlas = serde_yaml_ng::from_str(&fs::read_to_string(manifest)?)?;
        let mut decals = BTreeMap::new();
        for (feature, layer) in needed {
            let path = assets.join(format!("meta/map/{layer}/{}.yml", feature.feature));
            if !path.try_exists()? {
                continue;
            }
            let meta: Metadata = serde_yaml_ng::from_str(&fs::read_to_string(path)?)?;
            let size = meta.linear_decal.size;
            if size.iter().any(|n| !n.is_finite() || *n <= 0.) {
                return Err(Error::Format("linear decal dimensions"));
            }
            let water =
                layer == "rivers" && matches!(meta.subtype.as_deref(), Some("major" | "minor"));
            decals.insert(feature, (meta.linear_decal.name, size, water));
        }
        for bin in atlas.bins {
            if !valid_identifier(&bin.name) {
                return Err(Error::Format("decal atlas name"));
            }
            let layout: BTreeMap<String, Rect> = serde_yaml_ng::from_str(&fs::read_to_string(
                dir.join(format!("{}.yml", bin.name)),
            )?)?;
            let path = texture_path(&dir.join(format!("{}_00.dds", bin.name)))?;
            if !path.try_exists()? {
                continue;
            }
            let mut page = None;
            for (feature, (name, size, water)) in &decals {
                let Some(rect) = layout.get(name) else {
                    continue;
                };
                if rect.rotated {
                    continue;
                }
                if page.is_none() {
                    let t = load(&path, TextureRole::Diffuse)?;
                    page = Some(
                        RgbaImage::from_raw(t.width, t.height, t.rgba)
                            .ok_or(Error::Format("decal pixels"))?,
                    );
                }
                let Some(pixels) = &page else { continue };
                if rect.w == 0
                    || rect.h == 0
                    || rect.u > pixels.width()
                    || rect.v > pixels.height()
                    || rect.w > pixels.width() - rect.u
                    || rect.h > pixels.height() - rect.v
                {
                    return Err(Error::Format("decal atlas bounds"));
                }
                let image =
                    image::imageops::crop_imm(pixels, rect.u, rect.v, rect.w, rect.h).to_image();
                result.strips.insert(
                    feature.clone(),
                    Strip {
                        size: *size,
                        image,
                        water: *water,
                    },
                );
            }
        }
        result
            .strokes
            .retain(|s| result.strips.contains_key(&s.feature));
        Ok(result)
    }
}
