//! Named NPY payloads in trusted local Parquet map assets. Decoding is not size-capped.
use parquet::data_type::ByteArray;
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::record::Field;
use std::{collections::BTreeMap, fs::File};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ParquetMemberError {
    #[error("invalid Parquet archive: {0}")]
    Archive(#[from] parquet::errors::ParquetError),
    #[error("expected columns member (string), payload (binary)")]
    Schema,
    #[error("missing or duplicate required NPY member: {0}")]
    Member(String),
    #[error("invalid NPY payload: {0}")]
    Npy(#[from] ndarray_npy::ReadNpyError),
}

pub(crate) struct Members(BTreeMap<String, ByteArray>);

impl Members {
    pub(crate) fn read(file: File) -> Result<Self, ParquetMemberError> {
        let archive = SerializedFileReader::new(file)?;
        let mut members = BTreeMap::new();
        for row in archive.get_row_iter(None)? {
            let row = row?;
            let mut cols = row.get_column_iter();
            let (Some((key, Field::Str(name))), Some((value, Field::Bytes(payload))), None) =
                (cols.next(), cols.next(), cols.next())
            else {
                return Err(ParquetMemberError::Schema);
            };
            if key != "member" || value != "payload" {
                return Err(ParquetMemberError::Schema);
            }
            if members.insert(name.clone(), payload.clone()).is_some() {
                return Err(ParquetMemberError::Member(name.clone()));
            }
        }
        Ok(Self(members))
    }
    pub(crate) fn array<T: ndarray_npy::ReadNpyExt>(
        &mut self,
        name: &str,
    ) -> Result<T, ParquetMemberError> {
        let key = format!("{name}.npy");
        let bytes = self.0.remove(&key).ok_or(ParquetMemberError::Member(key))?;
        Ok(T::read_npy(bytes.data())?)
    }
}
