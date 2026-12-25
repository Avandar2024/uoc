//! Terrain array adapter for an explicitly selected legacy `terrain.npz`.
//!
//! The original loader reads arrays named `terrain` and `undef_terrain`:
//! `tools/map/decompiled_vector_map_base.py:389-400`. Array axes remain array
//! indices; this module does not infer `HexId`, world coordinates or neighbors.

use crate::parquet_members::{Members, ParquetMemberError};
use ndarray::Array2;
use ndarray_npy::{NpzReader, ReadNpzError};
use std::io::{Read, Seek};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TerrainRasterError {
    #[error("terrain archive is invalid: {0}")]
    Archive(#[from] ReadNpzError),
    #[error("invalid Parquet terrain archive: {0}")]
    Parquet(#[from] ParquetMemberError),
    #[error("terrain archive must contain exactly one array for each required name")]
    MissingOrDuplicateArray,
    #[error("terrain and undefined-mask dimensions do not match or are empty")]
    InvalidShape,
    #[error("ground dimensions do not match the map")]
    GroundShape,
    #[error("terrain array index is out of bounds")]
    OutOfBounds,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainRaster {
    terrain: Array2<u8>,
    undefined: Array2<bool>,
}

/// Static ground material indices, independent of movement terrain codes.
/// Source: tools/map/decompiled_vector_map_base.py, get_ground().
pub struct GroundRaster(Array2<u8>);

impl GroundRaster {
    pub fn read_npz(
        reader: impl Read + Seek,
        size: [usize; 2],
    ) -> Result<Self, TerrainRasterError> {
        let mut archive = NpzReader::new(reader)?;
        if archive
            .names()?
            .iter()
            .filter(|n| n.as_str() == "ground")
            .count()
            != 1
        {
            return Err(TerrainRasterError::MissingOrDuplicateArray);
        }
        let data: Array2<u8> = archive.by_name("ground")?;
        if data.is_empty() || data.shape() != size {
            return Err(TerrainRasterError::GroundShape);
        }
        Ok(Self(data))
    }

    pub fn index_at(&self, u: usize, v: usize) -> Result<u8, TerrainRasterError> {
        self.0
            .get((u, v))
            .copied()
            .ok_or(TerrainRasterError::OutOfBounds)
    }
}

impl TerrainRaster {
    /// Reads NumPy NPZ using the library's dtype and dimensionality checks.
    /// This API currently assumes a trusted local archive; it does not impose
    /// a decompression or allocation limit before loading arrays.
    pub fn read_npz(reader: impl Read + Seek) -> Result<Self, TerrainRasterError> {
        let mut archive = NpzReader::new(reader)?;
        let names = archive.names()?;
        for required in ["terrain", "undef_terrain"] {
            if names
                .iter()
                .filter(|name| name.as_str() == required)
                .count()
                != 1
            {
                return Err(TerrainRasterError::MissingOrDuplicateArray);
            }
        }
        let terrain: Array2<u8> = archive.by_name("terrain")?;
        let undefined: Array2<bool> = archive.by_name("undef_terrain")?;
        Self::from_arrays(terrain, undefined)
    }

    /// Load a trusted local Parquet derivative (one NPY payload per named row).
    pub fn read_parquet(file: std::fs::File) -> Result<Self, TerrainRasterError> {
        let mut members = Members::read(file)?;
        Self::from_arrays(members.array("terrain")?, members.array("undef_terrain")?)
    }

    fn from_arrays(
        terrain: Array2<u8>,
        undefined: Array2<bool>,
    ) -> Result<Self, TerrainRasterError> {
        if terrain.dim() != undefined.dim() || terrain.is_empty() {
            return Err(TerrainRasterError::InvalidShape);
        }
        Ok(Self { terrain, undefined })
    }

    pub fn shape(&self) -> (usize, usize) {
        self.terrain.dim()
    }

    /// Read the resolved terrain value for legacy predicates that do not consult the mask.
    pub fn resolved_code_at(&self, u: usize, v: usize) -> Result<u8, TerrainRasterError> {
        self.terrain
            .get((u, v))
            .copied()
            .ok_or(TerrainRasterError::OutOfBounds)
    }

    /// None denotes an explicitly undefined terrain cell; index errors are distinct.
    pub fn code_at(&self, first: usize, second: usize) -> Result<Option<u8>, TerrainRasterError> {
        let index = (first, second);
        let code = self
            .terrain
            .get(index)
            .ok_or(TerrainRasterError::OutOfBounds)?;
        let undefined = self
            .undefined
            .get(index)
            .ok_or(TerrainRasterError::OutOfBounds)?;
        Ok(if *undefined { None } else { Some(*code) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::array;
    use ndarray_npy::NpzWriter;
    use std::io::Cursor;

    #[test]
    fn reads_masked_cells_and_checks_bounds() {
        let mut writer = NpzWriter::new(Cursor::new(Vec::new()));
        writer
            .add_array("terrain", &array![[2u8, 3], [4, 5]])
            .unwrap();
        writer
            .add_array("undef_terrain", &array![[false, true], [false, false]])
            .unwrap();
        let mut buffer = writer.finish().unwrap();
        buffer.set_position(0);
        let raster = TerrainRaster::read_npz(buffer).unwrap();
        assert_eq!(raster.shape(), (2, 2));
        assert_eq!(raster.code_at(0, 0).unwrap(), Some(2));
        assert_eq!(raster.code_at(0, 1).unwrap(), None);
        assert!(matches!(
            raster.code_at(2, 0),
            Err(TerrainRasterError::OutOfBounds)
        ));
    }

    #[test]
    fn rejects_missing_mask_and_mismatched_shapes() {
        let mut missing = NpzWriter::new(Cursor::new(Vec::new()));
        missing.add_array("terrain", &array![[1u8]]).unwrap();
        let mut missing = missing.finish().unwrap();
        missing.set_position(0);
        assert!(matches!(
            TerrainRaster::read_npz(missing),
            Err(TerrainRasterError::MissingOrDuplicateArray)
        ));
        let mut mismatch = NpzWriter::new(Cursor::new(Vec::new()));
        mismatch.add_array("terrain", &array![[1u8, 2]]).unwrap();
        mismatch
            .add_array("undef_terrain", &array![[false]])
            .unwrap();
        let mut mismatch = mismatch.finish().unwrap();
        mismatch.set_position(0);
        assert!(matches!(
            TerrainRaster::read_npz(mismatch),
            Err(TerrainRasterError::InvalidShape)
        ));
    }

    #[test]
    #[ignore = "requires UOC_TERRAIN_NPZ pointing to local game data"]
    fn installed_terrain_raster_smoke() {
        let path = std::env::var_os("UOC_TERRAIN_NPZ").expect("set UOC_TERRAIN_NPZ");
        let file = std::fs::File::open(path).expect("open terrain raster");
        let raster = TerrainRaster::read_npz(file).expect("read terrain raster");
        assert!(raster.shape().0 > 0 && raster.shape().1 > 0);
    }
}
