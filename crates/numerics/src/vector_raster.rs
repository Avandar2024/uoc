//! Raw legacy hexside rasters; interpretation and map coordinates belong to callers.
//! Array names and dimensions: `tools/map/decompiled_vector_map_base.py:149-159`.
//! Undefined arrays contain line IDs, not boolean masks: see
//! `tools/map/processing/decompiled_calculate_traffic.py:8-25` and
//! `tools/map/processing/decompiled_calculate_rivers.py:49-70`.
use crate::parquet_members::{Members, ParquetMemberError};
use ndarray::{Array2, Array3};
use ndarray_npy::{NpzReader, ReadNpzError};
use std::io::{Read, Seek};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VectorRasterError {
    #[error("invalid line control points: {0}")]
    Line(ndarray_npy::ReadNpyError),
    #[error("vector archive is invalid: {0}")]
    Archive(#[from] ReadNpzError),
    #[error("invalid vector Parquet archive: {0}")]
    Parquet(#[from] ParquetMemberError),
    #[error("required vector array is absent or duplicated")]
    MissingOrDuplicateArray,
    #[error("vector arrays have incompatible or empty dimensions")]
    InvalidShape,
    #[error("vector raster index is out of bounds")]
    OutOfBounds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VectorSample {
    pub line_id: u32,
    pub kind: u8,
    /// Nonzero identifies a nearby line requiring further inspection.
    pub undefined_line_id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiverRaster {
    lines: Array3<u32>,
    kinds: Array3<u8>,
    undefined: Array2<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficRasterKind {
    Road,
    Rail,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficRaster {
    lines: Array3<u32>,
    kinds: Array3<u8>,
    undefined: Array3<u32>,
}

/// Beach identifiers on the three stored sides of each cell. Zero is absent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeachRaster(Array3<u32>);

impl BeachRaster {
    pub fn read_parquet(file: std::fs::File) -> Result<Self, VectorRasterError> {
        let edges: Array3<u32> = Members::read(file)?.array("beaches")?;
        check_shape(edges.dim())?;
        Ok(Self(edges))
    }

    pub fn shape(&self) -> (usize, usize) {
        let (u, v, _) = self.0.dim();
        (u, v)
    }

    pub fn has_beach(&self, u: usize, v: usize, side: usize) -> Result<bool, VectorRasterError> {
        self.0
            .get((u, v, side))
            .map(|&id| id != 0)
            .ok_or(VectorRasterError::OutOfBounds)
    }
}

fn check_names<R: Read + Seek>(
    archive: &mut NpzReader<R>,
    required: &[&str],
) -> Result<(), VectorRasterError> {
    let names = archive.names()?;
    if required.iter().any(|name| {
        names
            .iter()
            .filter(|actual| actual.as_str() == *name)
            .count()
            != 1
    }) {
        return Err(VectorRasterError::MissingOrDuplicateArray);
    }
    Ok(())
}

fn check_shape(shape: (usize, usize, usize)) -> Result<(), VectorRasterError> {
    if shape.0 == 0 || shape.1 == 0 || shape.2 != 3 {
        return Err(VectorRasterError::InvalidShape);
    }
    Ok(())
}

impl RiverRaster {
    /// Trusted local archives only: decompression and allocation are not capped.
    pub fn read_npz(reader: impl Read + Seek) -> Result<Self, VectorRasterError> {
        let mut archive = NpzReader::new(reader)?;
        check_names(&mut archive, &["rivers", "river_types", "undef_rivers"])?;
        let lines: Array3<u32> = archive.by_name("rivers")?;
        let kinds: Array3<u8> = archive.by_name("river_types")?;
        let undefined: Array2<u32> = archive.by_name("undef_rivers")?;
        Self::from_arrays(lines, kinds, undefined)
    }

    pub fn read_parquet(file: std::fs::File) -> Result<Self, VectorRasterError> {
        let mut m = Members::read(file)?;
        Self::from_arrays(
            m.array("rivers")?,
            m.array("river_types")?,
            m.array("undef_rivers")?,
        )
    }

    fn from_arrays(
        lines: Array3<u32>,
        kinds: Array3<u8>,
        undefined: Array2<u32>,
    ) -> Result<Self, VectorRasterError> {
        let shape = lines.dim();
        check_shape(shape)?;
        if kinds.dim() != shape || undefined.dim() != (shape.0, shape.1) {
            return Err(VectorRasterError::InvalidShape);
        }
        Ok(Self {
            lines,
            kinds,
            undefined,
        })
    }
    pub fn shape(&self) -> (usize, usize) {
        let (u, v, _) = self.lines.dim();
        (u, v)
    }
    pub fn sample(&self, u: usize, v: usize, t: usize) -> Result<VectorSample, VectorRasterError> {
        let idx = (u, v, t);
        Ok(VectorSample {
            line_id: *self.lines.get(idx).ok_or(VectorRasterError::OutOfBounds)?,
            kind: *self.kinds.get(idx).ok_or(VectorRasterError::OutOfBounds)?,
            undefined_line_id: *self
                .undefined
                .get((u, v))
                .ok_or(VectorRasterError::OutOfBounds)?,
        })
    }
}

impl TrafficRasterKind {
    fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Road => ("roads", "roads_type", "undef_roads"),
            Self::Rail => ("rail", "rail_type", "undef_rail"),
        }
    }
}

impl TrafficRaster {
    /// Trusted local archives only: decompression and allocation are not capped.
    pub fn read_npz(
        reader: impl Read + Seek,
        kind: TrafficRasterKind,
    ) -> Result<Self, VectorRasterError> {
        let mut archive = NpzReader::new(reader)?;
        let (line_name, type_name, undefined_name) = kind.names();
        check_names(&mut archive, &[line_name, type_name, undefined_name])?;
        let lines: Array3<u32> = archive.by_name(line_name)?;
        let kinds: Array3<u8> = archive.by_name(type_name)?;
        let undefined: Array3<u32> = archive.by_name(undefined_name)?;
        Self::from_arrays(lines, kinds, undefined)
    }

    pub fn read_parquet(
        file: std::fs::File,
        kind: TrafficRasterKind,
    ) -> Result<Self, VectorRasterError> {
        let mut m = Members::read(file)?;
        let (lines, kinds, undefined) = kind.names();
        Self::from_arrays(m.array(lines)?, m.array(kinds)?, m.array(undefined)?)
    }

    fn from_arrays(
        lines: Array3<u32>,
        kinds: Array3<u8>,
        undefined: Array3<u32>,
    ) -> Result<Self, VectorRasterError> {
        let shape = lines.dim();
        check_shape(shape)?;
        if kinds.dim() != shape || undefined.dim() != shape {
            return Err(VectorRasterError::InvalidShape);
        }
        Ok(Self {
            lines,
            kinds,
            undefined,
        })
    }
    pub fn shape(&self) -> (usize, usize) {
        let (u, v, _) = self.lines.dim();
        (u, v)
    }
    pub fn sample(&self, u: usize, v: usize, t: usize) -> Result<VectorSample, VectorRasterError> {
        let idx = (u, v, t);
        Ok(VectorSample {
            line_id: *self.lines.get(idx).ok_or(VectorRasterError::OutOfBounds)?,
            kind: *self.kinds.get(idx).ok_or(VectorRasterError::OutOfBounds)?,
            undefined_line_id: *self
                .undefined
                .get(idx)
                .ok_or(VectorRasterError::OutOfBounds)?,
        })
    }
}

/// Installed line control points can have either f32 or f64 coordinates.
/// A single point is valid and yields no segments via windows(2), as in
/// europe_10/lines/rivers/10361.npy. Reject empty or malformed point sets.
pub fn display_line(bytes: &[u8]) -> Result<Vec<[f32; 2]>, VectorRasterError> {
    use ndarray_npy::ReadNpyExt;
    let points = match Array2::<f32>::read_npy(bytes) {
        Ok(points) => points,
        Err(ndarray_npy::ReadNpyError::WrongDescriptor(_)) => Array2::<f64>::read_npy(bytes)
            .map_err(VectorRasterError::Line)?
            .mapv(|x| x as f32),
        Err(e) => return Err(VectorRasterError::Line(e)),
    };
    if points.ncols() != 2 || points.nrows() == 0 || !points.iter().all(|x| x.is_finite()) {
        return Err(VectorRasterError::InvalidShape);
    }
    Ok(points
        .rows()
        .into_iter()
        .map(|row| [row[0], row[1]])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::{Array, array};
    use ndarray_npy::{NpzWriter, WriteNpyExt};
    use std::io::Cursor;

    #[test]
    fn display_line_preserves_single_points_and_rejects_nonfinite_conversions() {
        let mut bytes = Vec::new();
        array![[1.5f32, 2.0]].write_npy(&mut bytes).unwrap();
        assert_eq!(display_line(&bytes).unwrap(), [[1.5, 2.0]]);

        bytes.clear();
        array![[1.5f64, 2.0], [3.0, 0.25]]
            .write_npy(&mut bytes)
            .unwrap();
        assert_eq!(display_line(&bytes).unwrap(), [[1.5, 2.0], [3.0, 0.25]]);

        bytes.clear();
        array![[f64::MAX, 0.0]].write_npy(&mut bytes).unwrap();
        assert!(matches!(
            display_line(&bytes),
            Err(VectorRasterError::InvalidShape)
        ));
    }

    #[test]
    fn traffic_preserves_types_and_undefined_line_ids() {
        let mut w = NpzWriter::new(Cursor::new(Vec::new()));
        w.add_array("roads", &array![[[0u32, 12, 0]]]).unwrap();
        w.add_array("roads_type", &array![[[0u8, 2, 0]]]).unwrap();
        w.add_array("undef_roads", &array![[[0u32, 8, 0]]]).unwrap();
        let mut bytes = w.finish().unwrap();
        bytes.set_position(0);
        let r = TrafficRaster::read_npz(bytes, TrafficRasterKind::Road).unwrap();
        assert_eq!(
            r.sample(0, 0, 1).unwrap(),
            VectorSample {
                line_id: 12,
                kind: 2,
                undefined_line_id: 8
            }
        );
        assert!(matches!(
            r.sample(0, 0, 3),
            Err(VectorRasterError::OutOfBounds)
        ));
    }
    #[test]
    fn river_checks_cell_mask_shape_and_direction_count() {
        let mut w = NpzWriter::new(Cursor::new(Vec::new()));
        w.add_array("rivers", &Array::<u32, _>::zeros((1, 2, 3)))
            .unwrap();
        w.add_array("river_types", &Array::<u8, _>::zeros((1, 2, 3)))
            .unwrap();
        w.add_array("undef_rivers", &array![[9u32, 0]]).unwrap();
        let mut bytes = w.finish().unwrap();
        bytes.set_position(0);
        let r = RiverRaster::read_npz(bytes).unwrap();
        assert_eq!(r.sample(0, 0, 2).unwrap().undefined_line_id, 9);
        let mut w = NpzWriter::new(Cursor::new(Vec::new()));
        w.add_array("rivers", &Array::<u32, _>::zeros((1, 2, 2)))
            .unwrap();
        w.add_array("river_types", &Array::<u8, _>::zeros((1, 2, 2)))
            .unwrap();
        w.add_array("undef_rivers", &array![[0u32, 0]]).unwrap();
        let mut bytes = w.finish().unwrap();
        bytes.set_position(0);
        assert!(matches!(
            RiverRaster::read_npz(bytes),
            Err(VectorRasterError::InvalidShape)
        ));
    }
    #[test]
    #[ignore = "requires UOC_VECTOR_DIR pointing to installed game_data"]
    fn installed_vector_archives_smoke() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("UOC_VECTOR_DIR").expect("set UOC_VECTOR_DIR"),
        );
        let river =
            RiverRaster::read_npz(std::fs::File::open(dir.join("rivers.npz")).unwrap()).unwrap();
        let road = TrafficRaster::read_npz(
            std::fs::File::open(dir.join("roads.npz")).unwrap(),
            TrafficRasterKind::Road,
        )
        .unwrap();
        let rail = TrafficRaster::read_npz(
            std::fs::File::open(dir.join("rail.npz")).unwrap(),
            TrafficRasterKind::Rail,
        )
        .unwrap();
        assert_eq!(river.shape(), road.shape());
        assert_eq!(river.shape(), rail.shape());
        assert!(
            river.sample(0, 0, 0).is_ok()
                && road.sample(0, 0, 0).is_ok()
                && rail.sample(0, 0, 0).is_ok()
        );
    }
}
