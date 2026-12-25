//! Static cinematic artwork only. Branch variants are independent gallery pages.
use crate::Error;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

#[derive(Deserialize)]
pub struct Projection {
    pub camera_fovy: f32,
    pub camera_pos: [f32; 3],
    pub camera_hpb: [f32; 3],
    pub map_sizes: BTreeMap<String, [f32; 3]>,
    pub map_transforms: BTreeMap<String, [f32; 4]>,
    pub map_uv_rect: BTreeMap<String, [f32; 4]>,
    pub map_border_size: BTreeMap<String, [f32; 2]>,
}

#[derive(Default, Deserialize)]
struct Variant {
    #[serde(default)]
    masks: Vec<[String; 2]>,
}
#[derive(Deserialize)]
struct Config {
    map: String,
    #[serde(default)]
    masks: Vec<[String; 2]>,
    #[serde(default)]
    segments_in: BTreeMap<String, Variant>,
    #[serde(default)]
    tokens_in: Vec<Variant>,
}

#[derive(Clone)]
pub struct Page {
    pub title: String,
    pub map: String,
    masks: Vec<[String; 2]>,
}
pub struct Gallery {
    root: PathBuf,
    pub projection: Projection,
    pub pages: Vec<Page>,
}

fn leaf(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}

impl Gallery {
    pub fn open(source: &Path, directory: &Path) -> Result<Self, Error> {
        if !directory.starts_with("_packages")
            || directory
                .components()
                .any(|p| !matches!(p, Component::Normal(_)))
        {
            return Err(Error::Format("campaign directory"));
        }
        let id = directory
            .file_stem()
            .and_then(|v| v.to_str())
            .ok_or(Error::Format("campaign id"))?;
        let base = source.join("_packages/base");
        let mut profiles: BTreeMap<String, serde_yaml_ng::Value> = serde_yaml_ng::from_str(
            &fs::read_to_string(base.join("config/campaign_render.yml"))?,
        )?;
        let projection = serde_yaml_ng::from_value(
            profiles
                .remove(id)
                .ok_or(Error::Format("campaign projection"))?,
        )?;
        let mut entries = fs::read_dir(source.join(directory).join("cinematics"))?
            .map(|e| e.map(|e| e.path()))
            .collect::<Result<Vec<_>, _>>()?;
        entries.sort();
        let mut pages = Vec::new();
        for dir in entries {
            let file = dir.join("campaign_map.yml");
            if !file.try_exists()? {
                continue;
            }
            let cfg: Config = serde_yaml_ng::from_str(&fs::read_to_string(file)?)?;
            let name = dir
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or(Error::Format("cinematic name"))?;
            let mut variants = vec![(name.to_owned(), cfg.masks)];
            variants.extend(
                cfg.segments_in
                    .into_iter()
                    .map(|(k, v)| (format!("{name} / {k}"), v.masks)),
            );
            variants.extend(
                cfg.tokens_in
                    .into_iter()
                    .enumerate()
                    .map(|(i, v)| (format!("{name} / variant {}", i + 1), v.masks)),
            );
            for (title, masks) in variants {
                if masks.is_empty()
                    || pages
                        .iter()
                        .any(|p: &Page| p.map == cfg.map && p.masks == masks)
                {
                    continue;
                }
                if !leaf(&cfg.map) || masks.len() > 4 || masks.iter().any(|[n, _]| !leaf(n)) {
                    return Err(Error::Format("campaign mask list"));
                }
                pages.push(Page {
                    title,
                    map: cfg.map.clone(),
                    masks,
                });
            }
        }
        if pages.is_empty() {
            return Err(Error::Format("no campaign mask pages"));
        }
        Ok(Self {
            root: base.join("assets/standalone_textures"),
            projection,
            pages,
        })
    }
    pub fn backdrop(&self, page: &Page) -> Result<crate::texture::Texture, Error> {
        crate::texture::load(
            &self.root.join("campaign").join(format!("{}.png", page.map)),
            crate::texture::TextureRole::Diffuse,
        )
    }
}

// Only retain decoded fields for the last requested page. Encoded PNG bytes
// are exact keys so equal masks under different names reuse the same field.
#[derive(Default)]
pub struct MaskCache(BTreeMap<Vec<u8>, Arc<Field>>);
struct Field {
    width: u32,
    height: u32,
    rg: Vec<u8>,
}
pub struct Layers {
    pub size: [u32; 2],
    pub order: [u32; 4],
    pub rg: Vec<u8>,
}
impl MaskCache {
    pub fn load(&mut self, gallery: &Gallery, page: &Page) -> Result<Layers, Error> {
        let mut next = BTreeMap::<Vec<u8>, Arc<Field>>::new();
        let mut fields = Vec::new();
        let mut order = [0; 4];
        let (mut width, mut height) = (0, 0);
        for (i, [name, hatch]) in page.masks.iter().enumerate() {
            order[i] = match hatch.as_str() {
                "hatch_allies" => 1,
                "hatch_axis" => 2,
                "hatch_soviet" => 3,
                "hatch_neutral" => 4,
                _ => return Err(Error::Format("campaign hatch")),
            };
            let data = fs::read(
                gallery
                    .root
                    .join("campaign_mask")
                    .join(format!("{name}.png")),
            )?;
            let field = if let Some(old) = next.get(&data).or_else(|| self.0.get(&data)) {
                old.clone()
            } else {
                let pixels = image::load_from_memory_with_format(&data, image::ImageFormat::Png)?
                    .into_luma8();
                let (w, h) = pixels.dimensions();
                if w > 4096 || h > 4096 {
                    return Err(Error::Format("campaign mask dimensions"));
                }
                let rg = uoc_numerics::distance_field::coverage_distance(
                    w as usize, h as usize, &pixels,
                )
                .map_err(|_| Error::Format("campaign mask field"))?;
                Arc::new(Field {
                    width: w,
                    height: h,
                    rg,
                })
            };
            width = width.max(field.width);
            height = height.max(field.height);
            next.insert(data, field.clone());
            fields.push(field);
        }
        // Preserve normalized map coordinates across the two installed sizes.
        let mut rg = Vec::with_capacity((width * height * 8) as usize);
        for f in fields {
            if (f.width, f.height) == (width, height) {
                rg.extend_from_slice(&f.rg);
            } else {
                for y in 0..height {
                    for x in 0..width {
                        let i =
                            2 * ((y * f.height / height) * f.width + x * f.width / width) as usize;
                        rg.extend_from_slice(&f.rg[i..i + 2]);
                    }
                }
            }
        }
        rg.resize((width * height * 8) as usize, 0);
        self.0 = next;
        Ok(Layers {
            size: [width, height],
            order,
            rg,
        })
    }
}
