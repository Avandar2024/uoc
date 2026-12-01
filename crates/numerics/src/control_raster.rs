//! Raw, explicitly selected scenario control arrays.
//! Sources: `state/gamelike/decompiled_gamelike.py:72-93,181-184`.
use crate::parquet_members::{Members, ParquetMemberError};
use ndarray::Array2;
use ndarray_npy::{NpzReader, ReadNpzError};
use std::io::{Read, Seek};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ControlRasterError {
    #[error("control archive is invalid: {0}")]
    Archive(#[from] ReadNpzError),
    #[error("invalid control Parquet archive: {0}")]
    Parquet(#[from] ParquetMemberError),
    #[error("required control array is missing or duplicated")]
    MissingOrDuplicateArray,
    #[error("control arrays have incompatible or empty dimensions")]
    InvalidShape,
    #[error("control raster index is out of bounds")]
    OutOfBounds,
}

#[derive(Clone, Debug)]
pub struct ControlRaster {
    playable: Array2<bool>,
    owner: Array2<u8>,
}

fn read_array<R: Read + Seek, A: ndarray_npy::ReadableElement>(
    reader: R,
    name: &str,
) -> Result<Array2<A>, ControlRasterError> {
    let mut archive = NpzReader::new(reader)?;
    if archive
        .names()?
        .iter()
        .filter(|actual| actual.as_str() == name)
        .count()
        != 1
    {
        return Err(ControlRasterError::MissingOrDuplicateArray);
    }
    Ok(archive.by_name(name)?)
}

impl ControlRaster {
    /// Trusted local archives only: decompression and allocation are not capped.
    pub fn read_npz(
        playable: impl Read + Seek,
        owner: impl Read + Seek,
    ) -> Result<Self, ControlRasterError> {
        let playable: Array2<bool> = read_array(playable, "playable")?;
        let owner: Array2<u8> = read_array(owner, "own")?;
        Self::from_arrays(playable, owner)
    }

    /// Read trusted converted scenario arrays without interpreting ownership codes.
    pub fn read_parquet(
        playable: std::fs::File,
        owner: std::fs::File,
    ) -> Result<Self, ControlRasterError> {
        Self::from_arrays(
            Members::read(playable)?.array("playable")?,
            Members::read(owner)?.array("own")?,
        )
    }

    fn from_arrays(playable: Array2<bool>, owner: Array2<u8>) -> Result<Self, ControlRasterError> {
        if playable.is_empty() || playable.dim() != owner.dim() {
            return Err(ControlRasterError::InvalidShape);
        }
        Ok(Self { playable, owner })
    }
    pub fn shape(&self) -> (usize, usize) {
        self.owner.dim()
    }
    /// Returns `(playable, raw owner code)` without interpreting phase or 255.
    pub fn sample(&self, u: usize, v: usize) -> Result<(bool, u8), ControlRasterError> {
        Ok((
            *self
                .playable
                .get((u, v))
                .ok_or(ControlRasterError::OutOfBounds)?,
            *self
                .owner
                .get((u, v))
                .ok_or(ControlRasterError::OutOfBounds)?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::array;
    use ndarray_npy::NpzWriter;
    use std::io::Cursor;
    #[test]
    fn reads_boolean_playable_and_raw_owner_without_conflating_values() {
        let mut p = NpzWriter::new(Cursor::new(Vec::new()));
        p.add_array("playable", &array![[true, false]]).unwrap();
        let mut o = NpzWriter::new(Cursor::new(Vec::new()));
        o.add_array("own", &array![[0u8, 255]]).unwrap();
        let mut p = p.finish().unwrap();
        p.set_position(0);
        let mut o = o.finish().unwrap();
        o.set_position(0);
        let r = ControlRaster::read_npz(p, o).unwrap();
        assert_eq!(r.sample(0, 0).unwrap(), (true, 0));
        assert_eq!(r.sample(0, 1).unwrap(), (false, 255));
        assert!(matches!(
            r.sample(1, 0),
            Err(ControlRasterError::OutOfBounds)
        ));
    }
    #[test]
    fn rejects_mismatched_dimensions() {
        let mut p = NpzWriter::new(Cursor::new(Vec::new()));
        p.add_array("playable", &array![[true, false]]).unwrap();
        let mut o = NpzWriter::new(Cursor::new(Vec::new()));
        o.add_array("own", &array![[0u8]]).unwrap();
        let mut p = p.finish().unwrap();
        p.set_position(0);
        let mut o = o.finish().unwrap();
        o.set_position(0);
        assert!(matches!(
            ControlRaster::read_npz(p, o),
            Err(ControlRasterError::InvalidShape)
        ));
    }
}
