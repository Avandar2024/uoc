//! Static diagnostic geometry. No heights flow back into movement or observation.
use bevy::{
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology},
    picking::mesh_picking::ray_cast::{Backfaces, ray_mesh_intersection},
    prelude::*,
};
use serde::Deserialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReliefError {
    #[error("map configuration unavailable: {0}")]
    Config(#[from] std::io::Error),
    #[error("invalid map configuration: {0}")]
    Metadata(#[from] serde_yaml_ng::Error),
    #[error("invalid map elevation: {0}")]
    Elevation(#[from] HeightError),
}
use std::{collections::BTreeMap, fs};
use uoc_domain::HexId;
use uoc_numerics::legacy_height::{HeightError, HeightTiles};
use uoc_rendering::diagnostic::CELL_RADIUS;

#[derive(Deserialize)]
struct Constants {
    tile: Tile,
}
#[derive(Deserialize)]
struct Tile {
    size: f64,
    height: f64,
    heightmap_sizes: Vec<usize>,
    texture_sizes: Vec<usize>,
    texture_offsets: Vec<usize>,
}
#[derive(Deserialize)]
struct Map {
    hexmap: HexMap,
    tile_size: f64,
}
#[derive(Deserialize)]
struct HexMap {
    radius: f64,
}

#[derive(Resource)]
pub struct Relief {
    patches: BTreeMap<HexId, Vec<[f32; 3]>>,
    indices: Vec<u32>,
    uv: Vec<[f32; 2]>,
}

fn lattice(n: i32) -> (Vec<Vec2>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut ids = BTreeMap::new();
    for q in -n..=n {
        for r in -n..=n {
            if (q + r).abs() > n {
                continue;
            }
            ids.insert((q, r), vertices.len() as u32);
            vertices.push(
                Vec2::new(q as f32 + r as f32 * 0.5, -r as f32 * 3f32.sqrt() * 0.5)
                    * (CELL_RADIUS / n as f32),
            );
        }
    }
    let mut indices = Vec::new();
    for (&(q, r), &a) in &ids {
        if let (Some(&e), Some(&f)) = (ids.get(&(q - 1, r)), ids.get(&(q, r - 1))) {
            indices.extend([a, e, f]);
        }
        if let (Some(&b), Some(&c)) = (ids.get(&(q + 1, r)), ids.get(&(q, r + 1))) {
            indices.extend([a, b, c]);
        }
    }
    (vertices, indices)
}

impl Relief {
    pub fn load(battle: &mut uoc_runtime::BattlePreview) -> Result<Self, ReliefError> {
        let root = &battle.map_root;
        let map: Map = serde_yaml_ng::from_str(&fs::read_to_string(root.join("map.yml"))?)?;
        let constants: Constants = serde_yaml_ng::from_str(&fs::read_to_string(
            root.join("../../../config/constants.yml"),
        )?)?;
        let t = constants.tile;
        let radius = map.hexmap.radius;
        if t.size != map.tile_size || !radius.is_finite() || radius <= 0. {
            return Err(HeightError::Invalid.into());
        }
        let mut tiles = HeightTiles::new(
            root.join("__cache/tiles"),
            t.size,
            t.height,
            *t.texture_sizes.first().ok_or(HeightError::Invalid)?,
            *t.texture_offsets.first().ok_or(HeightError::Invalid)?,
            *t.heightmap_sizes.first().ok_or(HeightError::Invalid)?,
        )?;
        let pitch = radius * 3f64.sqrt();
        let (points, indices) = lattice(10);
        let uv = points
            .iter()
            .map(|p| (*p / (2. * CELL_RADIUS) + Vec2::splat(0.5)).to_array())
            .collect();
        let mut patches = BTreeMap::new();
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        for (&(id, [u, v]), (key, at)) in battle.coordinates.iter().zip(&mut battle.positions) {
            if *key != id {
                return Err(HeightError::Invalid.into());
            }
            let cx = radius * (0.5 + 1.5 * u as f64);
            let cy = pitch * (v as f64 + 0.5 * (u & 1) as f64);
            let mut vertices = Vec::with_capacity(points.len());
            let mut top = f32::NEG_INFINITY;
            for p in &points {
                let h = (tiles.sample(cx + pitch * p.x as f64, cy + pitch * p.y as f64)? / pitch)
                    as f32;
                // Keep a stable anchor for selection and navigation.
                if p.length() <= 0.37 {
                    top = top.max(h);
                }
                high = high.max(h);
                low = low.min(h);
                vertices.push([p.x, h, p.y]);
            }

            at.y = top;
            for p in &mut vertices {
                p[1] -= top;
            }
            patches.insert(id, vertices);
        }
        eprintln!(
            "Terrain: {} patches, height range {low:.4}..{high:.4}",
            patches.len()
        );
        Ok(Self {
            patches,
            indices,
            uv,
        })
    }

    pub fn range(&self, id: HexId) -> Option<f32> {
        let (low, high) = self
            .patches
            .get(&id)?
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), p| {
                (min.min(p[1]), max.max(p[1]))
            });
        Some(high - low)
    }

    pub fn mesh(&self, id: HexId) -> Option<Mesh> {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
        let mut vertices = self.patches.get(&id)?.clone();
        let mut uv = self.uv.clone();
        let mut indices = self.indices.clone();
        let mut colors = vec![[1.0f32; 4]; vertices.len()];
        // Independent dark bevels close the cut edge at the fog boundary.
        // Never query an adjacent patch. Only the sampled top is pickable.
        let mut rim: Vec<_> = vertices
            .iter()
            .copied()
            .filter(|[x, _, z]| {
                let a = z.abs() / 3f32.sqrt();
                (x.abs() + a).max(2. * a) > CELL_RADIUS - 0.0001
            })
            .collect();
        rim.sort_by(|a, b| (-a[2]).atan2(a[0]).total_cmp(&(-b[2]).atan2(b[0])));
        for i in 0..rim.len() {
            let [x, y, z] = rim[i];
            let [u, v, w] = rim[(i + 1) % rim.len()];
            let k = vertices.len() as u32;
            vertices.extend([[x, y - 0.18, z], [u, v - 0.18, w], [x, y, z], [u, v, w]]);
            uv.extend([[0.5, 0.5]; 4]);
            colors.extend([[0.04, 0.04, 0.04, 1.]; 2]);
            colors.extend([[0.35, 0.29, 0.25, 1.]; 2]);
            indices.extend([k, k + 1, k + 2, k + 2, k + 1, k + 3]);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.insert_indices(Indices::U32(indices));
        mesh.compute_area_weighted_normals();
        Some(mesh)
    }

    pub fn hit(&self, id: HexId, at: Vec3, ray: Ray3d) -> Option<f32> {
        ray_mesh_intersection(
            ray,
            &Affine3A::from_translation(at),
            self.patches.get(&id)?,
            None,
            Some(&self.indices),
            None,
            Backfaces::Cull,
        )
        .map(|hit| hit.distance)
    }
}

#[test]
fn hex_has_complete_upward_faces_and_picks_elevated_surface() {
    let (points, indices) = lattice(10);
    assert_eq!(indices.len(), 1800);
    let vertices: Vec<_> = points.iter().map(|p| [p.x, 0., p.y]).collect();
    for face in indices.chunks_exact(3) {
        let p = |i: usize| Vec3::from(vertices[face[i] as usize]);
        assert!((p(1) - p(0)).cross(p(2) - p(0)).y > 0.);
    }
    let id = HexId(7);
    let terrain = Relief {
        indices,
        patches: BTreeMap::from([(id, vertices)]),
        uv: vec![],
    };
    let ray = Ray3d::new(Vec3::new(0.01, 4., 0.02), Dir3::NEG_Y);
    assert!((terrain.hit(id, Vec3::Y, ray).unwrap() - 3.).abs() < 1e-5);
}

#[test]
#[ignore = "requires the installed St. Vith scenario and LOD0 cache"]
fn installed_height_tiles_match_the_playable_board() {
    let mut battle = uoc_runtime::BattlePreview::load(std::path::Path::new(
        "_packages/dlc10/data/campaigns/ardennes.usc/scenarios/st_vith",
    ))
    .unwrap();
    let terrain = Relief::load(&mut battle).unwrap();
    assert_eq!(terrain.patches.len(), battle.positions.len());
    assert!(
        battle
            .positions
            .iter()
            .any(|(id, _)| terrain.range(*id).unwrap() > 0.05)
    );
    for (id, at) in battle.positions {
        let mesh = terrain.mesh(id).unwrap();
        assert_eq!(mesh.count_vertices(), 331 + 60 * 4);
        assert_eq!(mesh.indices().unwrap().len(), (600 + 120) * 3);
        let hit = terrain
            .hit(
                id,
                at,
                Ray3d::new(at + Vec3::Y + Vec3::X * 0.01, Dir3::NEG_Y),
            )
            .unwrap();
        assert!((1.0 - 1e-5..1.3).contains(&hit));
    }
}
