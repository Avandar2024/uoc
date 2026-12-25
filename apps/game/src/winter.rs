//! Installed Ardennes winter art. Original files stay in the selected installation.
use crate::art::{BoardArt, Error, model};
use bevy::prelude::*;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
};
use uoc_domain::HexId;
use uoc_numerics::legacy_hex_geometry::LegacyHexGeometry;
use uoc_runtime::BattlePreview;

#[derive(Deserialize)]
struct Feature {
    name: String,
    position: [f64; 2],
    height: f32,
    angle: f32,
    scale: f32,
}
struct Instance {
    model: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    local: Transform,
}
pub struct Winter {
    features: BTreeMap<HexId, Vec<Instance>>,
}

fn files(dir: PathBuf, ext: &str) -> Result<Vec<PathBuf>, Error> {
    let mut paths = fs::read_dir(dir)?
        .map(|f| f.map(|x| x.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.retain(|p| p.extension().is_some_and(|e| e == ext));
    paths.sort();
    Ok(paths)
}

fn material(world: &mut World, image: Image, cutout: bool) -> Handle<StandardMaterial> {
    let texture = world.resource_mut::<Assets<Image>>().add(image);
    world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color_texture: Some(texture),
            perceptual_roughness: 0.95,
            alpha_mode: if cutout {
                AlphaMode::Mask(0.45)
            } else {
                AlphaMode::Opaque
            },
            double_sided: cutout,
            cull_mode: if cutout {
                None
            } else {
                Some(bevy::render::render_resource::Face::Back)
            },
            ..default()
        })
}

impl Winter {
    pub fn load(world: &mut World, battle: &BattlePreview) -> Result<Option<Self>, Error> {
        let root = &battle.map_root;
        if battle.ground_weather != "snow" || !root.ends_with("ardennes") {
            return Ok(None);
        }
        let assets = root.join("../../../assets");
        #[derive(Deserialize)]
        struct Metadata {
            hexmap: Grid,
        }
        #[derive(Deserialize)]
        struct Grid {
            radius: f64,
            size: [usize; 2],
        }
        let grid =
            serde_yaml_ng::from_str::<Metadata>(&fs::read_to_string(root.join("map.yml"))?)?.hexmap;
        let geo = LegacyHexGeometry::new(grid.size[0], grid.size[1], grid.radius)
            .map_err(|_| Error::Format("map geometry"))?;
        let pitch = grid.radius as f32 * 3f32.sqrt();
        let mut ids = BTreeMap::new();
        for (&(id, [u, v]), &(_, at)) in battle.coordinates.iter().zip(&battle.positions) {
            let p = Vec2::new(
                (0.5 + 1.5 * u as f32) * grid.radius as f32,
                (v as f32 + 0.5 * (u & 1) as f32) * pitch,
            );
            ids.insert((u as usize, v as usize), (id, p, at.y));
        }
        let tex = |path: &str| -> Result<Image, Error> {
            crate::art::diffuse(&crate::art::texture_path(&assets.join(path))?)
        };
        let trees = material(world, tex("atlases/trees_d/0001_0512.png")?, true);
        let buildings = material(world, tex("textures/model_d/city_ATLAS_d.dds")?, false);
        let mut models: BTreeMap<String, Handle<Mesh>> = BTreeMap::new();
        let mut features: BTreeMap<_, Vec<Instance>> = BTreeMap::new();
        let mut add = |f: Feature| -> Result<(), Error> {
            let Ok(cell) = geo.cell(f.position) else {
                return Ok(());
            };
            let Some(&(id, center, top)) = ids.get(&cell) else {
                return Ok(());
            };
            if !f
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !f.height.is_finite()
                || !f.angle.is_finite()
                || !(0.01..10.).contains(&f.scale)
            {
                return Err(Error::Format("feature transform"));
            }
            let tree = f.name.starts_with("tree_");
            let handle = match models.entry(f.name.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.get().clone(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let mesh = if tree {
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
                    };
                    e.insert(world.resource_mut::<Assets<Mesh>>().add(mesh))
                        .clone()
                }
            };
            let delta = (Vec2::new(f.position[0] as f32, f.position[1] as f32) - center) / pitch;
            let local = Transform::from_xyz(delta.x, f.height / pitch - top, delta.y)
                .with_scale(Vec3::splat(f.scale / pitch))
                .with_rotation(Quat::from_rotation_y(-f.angle.to_radians()));
            features.entry(id).or_default().push(Instance {
                model: handle,
                material: if tree {
                    trees.clone()
                } else {
                    buildings.clone()
                },
                local,
            });
            Ok(())
        };
        for folder in ["cities", "houses"] {
            for path in files(root.join("features").join(folder), "yml")? {
                for f in serde_yaml_ng::from_str::<Vec<Feature>>(&fs::read_to_string(path)?)? {
                    add(f)?;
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
                add(Feature {
                    name,
                    position: [value()?, value()?],
                    height: value()? as f32,
                    angle: value()? as f32,
                    scale: value()? as f32,
                })?;
            }
        }
        eprintln!(
            "Ardennes winter: {} static features, {} shared meshes",
            features.values().map(Vec::len).sum::<usize>(),
            models.len()
        );
        world.insert_resource(bevy::light::GlobalAmbientLight {
            color: Color::srgb(0.76, 0.86, 1.),
            brightness: 1500.,
            ..default()
        });
        Ok(Some(Self { features }))
    }
}

impl BoardArt for Winter {
    fn attach(&self, commands: &mut Commands, parent: Entity, id: HexId) {
        if let Some(features) = self.features.get(&id) {
            for f in features {
                commands.spawn((
                    ChildOf(parent),
                    Mesh3d(f.model.clone()),
                    MeshMaterial3d(f.material.clone()),
                    f.local,
                    Pickable::IGNORE,
                ));
            }
        }
    }
}

#[test]
#[ignore = "requires the installed Ardennes winter map"]
fn installed_winter_features_follow_visibility() {
    use std::path::Path;
    use uoc_presentation::{PresentationPlugin, VisibleFrame};
    let mut battle = BattlePreview::load(Path::new(
        "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
    ))
    .unwrap();
    let relief = crate::relief::Relief::load(&mut battle).unwrap();
    let hits = |battle: &BattlePreview, terrain: &crate::relief::Relief| {
        battle
            .positions
            .iter()
            .map(|&(id, at)| {
                let ray = Ray3d::new(Vec3::new(at.x + 0.01, 3., at.z), Dir3::NEG_Y);
                terrain.hit(id, at, ray).unwrap()
            })
            .collect::<Vec<_>>()
    };
    let original = hits(&battle, &relief);
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<StandardMaterial>>();
    let winter = Winter::load(app.world_mut(), &battle).unwrap().unwrap();
    for (before, after) in original.into_iter().zip(hits(&battle, &relief)) {
        assert!((before - after).abs() < 1e-5);
    }

    let id = *winter.features.keys().next().unwrap();
    let count = winter.features[&id].len();
    let layout = uoc_rendering::RenderSpatialLayout::from_positions(battle.positions).unwrap();
    app.insert_resource(crate::art::BoardSkin(Box::new(winter)))
        .insert_resource(layout)
        .insert_resource(relief)
        .add_plugins((PresentationPlugin, crate::preview_board::PreviewBoard));
    app.world_mut()
        .resource_mut::<VisibleFrame>()
        .accept(uoc_observation::PlayerObservation::from_filtered_parts(
            uoc_domain::FactionId(1),
            0,
            uoc_observation::VisibleParts {
                visible_hexes: [id].into(),
                ..default()
            },
        ))
        .unwrap();
    app.update();
    let mut q = app.world_mut().query::<&Mesh3d>();
    assert_eq!(q.iter(app.world()).count(), count + 1);
    app.world_mut().resource_mut::<VisibleFrame>().clear();
    app.update();
    assert_eq!(q.iter(app.world()).count(), 0);
}
