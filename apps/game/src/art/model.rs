//! Installed static model reader for buildings, trees and troop figures.
//! tools/decompiled_model_tools.py:43–51,70–84. No file export.
use super::*;
use bevy::mesh::{Indices, PrimitiveTopology};
use std::io::Read;
use zip::ZipArchive;

fn member(file: &mut ZipArchive<fs::File>, name: &str) -> Result<(String, Vec<u8>), Error> {
    let mut f = file.by_name(name)?;
    let mut prefix = [0; 10];
    f.read_exact(&mut prefix)?;
    if &prefix[..8] != b"\x93NUMPY\x01\x00" {
        return Err(Error::Format("NPY version"));
    }
    let mut header = vec![0; u16::from_le_bytes([prefix[8], prefix[9]]) as usize];
    f.read_exact(&mut header)?;
    let header = String::from_utf8(header).map_err(|_| Error::Format("NPY encoding"))?;
    if !header.contains("'fortran_order': False") {
        return Err(Error::Format("array order"));
    }
    let mut bytes = Vec::new();
    f.take(4_194_305).read_to_end(&mut bytes)?;
    if bytes.len() > 4_194_304 {
        return Err(Error::Format("member size"));
    }
    Ok((header, bytes))
}

pub(crate) fn part(path: &Path, index: usize) -> Result<Mesh, Error> {
    let mut archive = ZipArchive::new(fs::File::open(path)?)?;
    let (header, vertices) = member(&mut archive, &format!("{index:03}_mesh.npy"))?;
    let stride=if header.contains("[('pos', '<f4', (3,)), ('n', '<u4'), ('t', '<u4'), ('b', '<u4'), ('uv', '<u2', (2,))]"){28}
    else if header.contains("[('pos', '<f4', (3,)), ('n', '<f4', (3,)), ('t', '<f4', (3,)), ('b', '<f4', (3,)), ('uv', '<u2', (2,))]"){52}
    else{return Err(Error::Format("model layout"))};
    if vertices.len() % stride != 0 {
        return Err(Error::Format("model stride"));
    }
    let mut pos = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    for v in vertices.chunks_exact(stride) {
        let word = |i: usize| u32::from_le_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]]);
        let p = [0, 4, 8].map(|i| f32::from_bits(word(i)));
        if !Vec3::from(p).is_finite() {
            return Err(Error::Format("model coordinate"));
        }
        pos.push(p);
        let normal = if stride == 28 {
            [0, 10, 20].map(|i| ((word(12) >> i) & 1023u32) as f32 / 511.5 - 1.)
        } else {
            [12, 16, 20].map(|i| f32::from_bits(word(i)))
        };
        if !Vec3::from(normal).is_finite() {
            return Err(Error::Format("model normal"));
        }
        normals.push(normal);
        uv.push([
            (word(stride - 4) & 65535) as f32 / 65535.,
            (word(stride - 4) >> 16) as f32 / 65535.,
        ]);
    }
    let (header, bytes) = member(&mut archive, &format!("{index:03}_indices.npy"))?;
    let ids: Vec<u16> = if header.contains("'|u1'") {
        bytes.into_iter().map(u16::from).collect()
    } else if header.contains("'<u2'") && bytes.len() % 2 == 0 {
        bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect()
    } else {
        return Err(Error::Format("index type"));
    };
    if ids.is_empty() || ids.len() % 3 != 0 || ids.iter().any(|&i| i as usize >= pos.len()) {
        return Err(Error::Format("triangle indices"));
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_indices(Indices::U16(ids));
    Ok(mesh)
}

pub(crate) fn tree(path: &Path, row: f32) -> Result<Mesh, Error> {
    let mut archive = ZipArchive::new(fs::File::open(path)?)?;
    let (header, vertices) = member(&mut archive, "000_mesh.npy")?;
    if !header.contains(
        "[('pos', '<f4', (3,)), ('sn', '<f4', (3,)), ('gn', '<f4', (3,)), ('uv', '<f4', (2,))]",
    ) || vertices.len() % 132 != 0
        || vertices.is_empty()
    {
        return Err(Error::Format("tree layout"));
    }
    let mut pos = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    for v in vertices.chunks_exact(44) {
        let word = |i: usize| f32::from_le_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]]);
        if !(0..11).all(|i| word(i * 4).is_finite()) {
            return Err(Error::Format("tree coordinate"));
        }
        pos.push([0, 4, 8].map(word));
        normals.push([12, 16, 20].map(word));
        uv.push([
            0.5 + 0.5 * word(36).clamp(0.003, 0.997),
            row + 0.5 * word(40).clamp(0.003, 0.997),
        ]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    Ok(mesh)
}
