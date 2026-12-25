//! Clip the relief top against each linear decal in local XZ coordinates.
use crate::{
    art::Error,
    relief::Relief,
    scene::StaticBoard,
    texture::{TextureRole, material_rgba},
};
use bevy::{
    asset::{AssetPath, embedded_asset, embedded_path},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::BTreeMap;
use uoc_assets::lines::{Lines, Stroke, StyleKey};
use uoc_domain::{BoardTerrain, HexId};

type LineMaterial = ExtendedMaterial<StandardMaterial, LineSurface>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct LineSurface {
    #[texture(110, dimension = "3d")]
    #[sampler(111)]
    lut: Option<Handle<Image>>,
    #[texture(100)]
    #[sampler(101)]
    strip: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    first_normal: Option<Handle<Image>>,
    #[texture(104)]
    second_normal: Option<Handle<Image>>,
    #[uniform(105)]
    first_flow: Vec4,
    #[uniform(106)]
    second_flow: Vec4,
}

impl crate::colorgrade::Graded for LineSurface {
    fn terrain_slot(&mut self) -> Option<&mut Option<Handle<Image>>> {
        Some(&mut self.lut)
    }
}

impl MaterialExtension for LineSurface {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("map_line.wesl")).with_source("embedded"),
        )
    }
}

#[derive(Resource, Default)]
pub(crate) struct MapLines {
    styles: BTreeMap<StyleKey, Handle<LineMaterial>>,
    cells: BTreeMap<HexId, BTreeMap<StyleKey, LinePatch>>,
}

#[derive(Default)]
struct LinePatch {
    segments: Vec<Segment>,
    mesh: std::sync::OnceLock<Option<Handle<Mesh>>>,
}

struct Segment {
    start: Vec2,
    end: Vec2,
    direction: Vec2,
    entry: Vec2,
    exit: Vec2,
    half_width: f32,
    u_start: f32,
    u_scale: f32,
}

// Adjacent segments share the angle bisector at bends. Limit the miter
// length to twice the half width at sharp reversals.
fn join(
    direction: Vec2,
    neighbor: Option<&Stroke>,
    line: usize,
    point: Vec2,
    entering: bool,
) -> Vec2 {
    let Some(other) = neighbor.filter(|s| s.line == line) else {
        return direction;
    };
    let a = Vec2::from(other.a);
    let b = Vec2::from(other.b);
    if (if entering { b } else { a }) != point {
        return direction;
    }
    let bisector = (direction + (b - a).normalize_or_zero()).normalize_or_zero();
    if bisector.dot(direction) >= 0.5 {
        bisector
    } else {
        direction
    }
}

pub(super) fn install(
    app: &mut App,
    board: &StaticBoard,
    lines: Lines,
    waves: Option<&super::water::Waves>,
) -> Result<(), Error> {
    let Lines { strokes, strips } = lines;
    if strokes.is_empty() {
        return Ok(());
    }
    embedded_asset!(app, "map_line.wesl");
    crate::colorgrade::register::<LineSurface>(app);
    let world = app.world_mut();
    let pitch = board.pitch();
    let mut map_lines = MapLines::default();
    // Index the approved centers only, so large maps can skip distant strokes.
    let bucket = |x: f32| (x / pitch).floor() as i32;
    let mut columns = BTreeMap::<i32, Vec<(HexId, Vec2)>>::new();
    for &(id, uv) in &board.coordinates {
        if matches!(
            board.terrain_by_hex.get(&id),
            None | Some(BoardTerrain::Sea)
        ) {
            continue;
        }
        let center = board.center(uv);
        columns
            .entry(bucket(center.x))
            .or_default()
            .push((id, center));
    }
    for (i, s) in strokes.iter().enumerate() {
        let Some(strip) = strips.get(&s.feature) else {
            continue;
        };
        let [period, width] = strip.size;
        let a = Vec2::from(s.a);
        let b = Vec2::from(s.b);
        let direction = (b - a).normalize();
        let margin = pitch * crate::diagnostic::CELL_RADIUS + width;
        let lo = a.min(b) - margin;
        let hi = a.max(b) + margin;
        let entry = join(
            direction,
            i.checked_sub(1).and_then(|j| strokes.get(j)),
            s.line,
            a,
            true,
        );
        let exit = join(direction, strokes.get(i + 1), s.line, b, false);
        for (_, column) in columns.range(bucket(lo.x)..=bucket(hi.x)) {
            for &(id, center) in column {
                if !center.cmpge(lo).all() || !center.cmple(hi).all() {
                    continue;
                }
                map_lines
                    .cells
                    .entry(id)
                    .or_default()
                    .entry(s.feature.clone())
                    .or_default()
                    .segments
                    .push(Segment {
                        start: (a - center) / pitch,
                        end: (b - center) / pitch,
                        direction,
                        entry,
                        exit,
                        half_width: width / (2. * pitch),
                        u_start: s.distance / period,
                        u_scale: pitch / period,
                    });
            }
        }
    }
    let lut = crate::colorgrade::terrain(world);
    for (name, strip) in strips {
        let water = waves.filter(|_| strip.water);
        let [first_flow, second_flow] = water.map(|w| w.flows).unwrap_or_default();
        let (w, h) = strip.image.dimensions();
        let mut image = material_rgba(TextureRole::Diffuse, w, h, 1, strip.image.into_raw())?;
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        let texture = world.resource_mut::<Assets<Image>>().add(image);
        let paint = world
            .resource_mut::<Assets<LineMaterial>>()
            .add(ExtendedMaterial {
                extension: LineSurface {
                    lut: lut.clone(),
                    strip: texture,
                    first_normal: water.map(|w| w.normals[0].clone()),
                    second_normal: water.map(|w| w.normals[1].clone()),
                    first_flow,
                    second_flow,
                },
                base: StandardMaterial {
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: 0.95,
                    depth_bias: 2. + name.layer_order as f32,
                    ..default()
                },
            });
        map_lines.styles.insert(name, paint);
    }
    world.insert_resource(map_lines);
    Ok(())
}

impl MapLines {
    pub(super) fn attach(
        &self,
        id: HexId,
        parent: Entity,
        terrain: &Relief,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) {
        let Some(styles) = self.cells.get(&id) else {
            return;
        };
        for (name, patch) in styles {
            let Some(paint) = self.styles.get(name) else {
                continue;
            };
            let handle = patch.mesh.get_or_init(|| {
                let mut ribbon = Ribbon::default();
                for face in terrain.top_faces(id) {
                    for segment in &patch.segments {
                        ribbon.add(face, segment);
                    }
                }
                ribbon.finish().map(|mesh| meshes.add(mesh))
            });
            if let Some(mesh) = handle {
                commands.spawn((
                    ChildOf(parent),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(paint.clone()),
                    Pickable::IGNORE,
                    NotShadowCaster,
                ));
            }
        }
    }
}

#[derive(Default)]
struct Ribbon {
    positions: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Ribbon {
    fn add(&mut self, face: [Vec3; 3], s: &Segment) {
        let side = s.direction.perp();
        let planes = [
            (s.start, s.entry, 0.),
            (s.end, -s.exit, 0.),
            (s.start, side, s.half_width),
            (s.start, -side, s.half_width),
        ];
        // Four cuts of a convex triangle yield at most seven vertices.
        // Interpolate in 3D to retain the exact elevation of the source face.
        let mut polygon = [Vec3::ZERO; 7];
        polygon[..3].copy_from_slice(&face);
        let mut count = 3;
        for (origin, normal, offset) in planes {
            let distance = |p: Vec3| (Vec2::new(p.x, p.z) - origin).dot(normal) + offset;
            let input = polygon;
            let mut prev = input[count - 1];
            let mut d0 = distance(prev);
            let mut written = 0;
            for &p in &input[..count] {
                let d1 = distance(p);
                if (d0 < 0. && d1 > 0.) || (d0 > 0. && d1 < 0.) {
                    polygon[written] = prev.lerp(p, d0 / (d0 - d1));
                    written += 1;
                }
                if d1 >= 0. {
                    polygon[written] = p;
                    written += 1;
                }
                prev = p;
                d0 = d1;
            }
            if written < 3 {
                return;
            }
            count = written;
        }
        let base = self.positions.len() as u32;
        for &p in &polygon[..count] {
            let delta = Vec2::new(p.x, p.z) - s.start;
            self.positions.push(p.to_array());
            self.uv.push([
                s.u_start + delta.dot(s.direction) * s.u_scale,
                0.5 + delta.dot(side) / (2. * s.half_width),
            ]);
        }
        for i in 2..count as u32 {
            self.indices.extend([base, base + i - 1, base + i]);
        }
    }

    fn finish(self) -> Option<Mesh> {
        if self.indices.is_empty() {
            return None;
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh.compute_area_weighted_normals();
        Some(mesh)
    }
}
