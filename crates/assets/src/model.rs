//! Installed vertex layouts from tools/decompiled_model_tools.py:43–51,70–84.
//! npyz validates the record fields and converts scalar endianness.
use crate::Error;
use npyz::{NpyFile, NpyHeader, Order};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

#[derive(Default)]
pub struct Geometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub indices: Option<Vec<u16>>,
}

// Field names match the structured dtype, including the tangent basis.
// The renderer regenerates tangents after merging the parts.
#[derive(npyz::Deserialize)]
struct Packed {
    pos: [f32; 3],
    n: u32,
    t: u32,
    b: u32,
    uv: [u16; 2],
}

#[derive(npyz::Deserialize)]
struct Float {
    pos: [f32; 3],
    n: [f32; 3],
    t: [f32; 3],
    b: [f32; 3],
    uv: [u16; 2],
}

#[derive(npyz::Deserialize)]
struct Tree {
    pos: [f32; 3],
    sn: [f32; 3],
    gn: [f32; 3],
    uv: [f32; 2],
}

fn member(archive: &mut ZipArchive<File>, name: &str) -> Result<NpyFile<Cursor<Vec<u8>>>, Error> {
    const MAX_DATA: u64 = 4 * 1024 * 1024;
    const MAX_FILE: u64 = MAX_DATA + 65536 + 10;
    let mut bytes = Vec::new();
    archive
        .by_name(name)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Error::Format("model member size"));
    }
    let mut cursor = Cursor::new(bytes);
    let header = NpyHeader::from_reader(&mut cursor)?;
    let bytes = cursor.get_ref().len() as u64 - cursor.position();
    let expected = header
        .dtype()
        .num_bytes()
        .and_then(|stride| header.len().checked_mul(stride as u64));
    if header.order() != Order::C || bytes == 0 || bytes > MAX_DATA || expected != Some(bytes) {
        return Err(Error::Format("invalid model array size or order"));
    }
    Ok(NpyFile::with_header(header, cursor))
}

impl Geometry {
    fn vertex(&mut self, pos: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Result<(), Error> {
        if !pos.iter().chain(&normal).chain(&uv).all(|x| x.is_finite()) {
            return Err(Error::Format("non-finite model vertex"));
        }
        self.positions.push(pos);
        self.normals.push(normal);
        self.uv.push(uv);
        Ok(())
    }
}

pub fn part(path: &Path, index: usize) -> Result<Geometry, Error> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    let vertices = member(&mut archive, &format!("{index:03}_mesh.npy"))?;
    let mut mesh = Geometry::default();
    let uv = |v: [u16; 2]| v.map(|x| f32::from(x) / 65535.);
    match vertices.try_data::<Packed>() {
        Ok(rows) => {
            for row in rows {
                let row = row?;
                let _basis = (row.t, row.b);
                let normal =
                    [0, 10, 20].map(|shift| ((row.n >> shift) & 1023u32) as f32 / 511.5 - 1.);
                mesh.vertex(row.pos, normal, uv(row.uv))?;
            }
        }
        Err(vertices) => {
            for row in vertices
                .data::<Float>()
                .map_err(|_| Error::Format("model layout"))?
            {
                let row = row?;
                if !row.t.iter().chain(&row.b).all(|x| x.is_finite()) {
                    return Err(Error::Format("model tangent"));
                }
                mesh.vertex(row.pos, row.n, uv(row.uv))?;
            }
        }
    }
    let indices = member(&mut archive, &format!("{index:03}_indices.npy"))?;
    let ids = match indices.try_data::<u8>() {
        Ok(rows) => rows
            .map(|r| r.map(u16::from))
            .collect::<std::io::Result<Vec<_>>>()?,
        Err(indices) => indices.into_vec::<u16>()?,
    };
    if ids.len() % 3 != 0 || ids.iter().any(|&i| usize::from(i) >= mesh.positions.len()) {
        return Err(Error::Format("triangle indices"));
    }
    mesh.indices = Some(ids);
    Ok(mesh)
}

pub fn tree(path: &Path, row: f32) -> Result<Geometry, Error> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    let vertices = member(&mut archive, "000_mesh.npy")?;
    if vertices.len() % 3 != 0 {
        return Err(Error::Format("tree triangles"));
    }
    let mut mesh = Geometry::default();
    for vertex in vertices
        .data::<Tree>()
        .map_err(|_| Error::Format("tree layout"))?
    {
        let v = vertex?;
        if !v.gn.iter().chain(&v.uv).all(|x| x.is_finite()) {
            return Err(Error::Format("tree coordinate"));
        }
        mesh.vertex(
            v.pos,
            v.sn,
            [
                0.5 + 0.5 * v.uv[0].clamp(0.003, 0.997),
                row + 0.5 * v.uv[1].clamp(0.003, 0.997),
            ],
        )?;
    }
    Ok(mesh)
}
