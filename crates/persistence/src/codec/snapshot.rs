use super::*;
use crate::{SNAPSHOT_FORMAT_VERSION, SnapshotMeta, hash_bytes, verify_hash};
const CAP: u64 = 256 * 1024 * 1024;

fn version(found: u32) -> PersistenceResult<()> {
    if found == 0 || found != SNAPSHOT_FORMAT_VERSION {
        return Err(PersistenceError::UnsupportedVersion {
            kind: "snapshot",
            found,
            current: SNAPSHOT_FORMAT_VERSION,
        });
    }
    Ok(())
}
impl CborZstdSnapshotCodec {
    /// The caller must supply the digest of the matching committed record.
    pub fn encode_at(
        &self,
        checkpoint: &CommittedCheckpoint,
        head: Digest,
    ) -> PersistenceResult<EncodedSnapshot> {
        version(checkpoint.format_version())?;
        if (checkpoint.revision() == 0) != (head == Digest::ZERO) {
            return Err(PersistenceError::IntegrityMismatch);
        }
        let compressed_bytes = self.compress(checkpoint.bytes())?;
        Ok(EncodedSnapshot {
            meta: SnapshotMeta {
                revision: checkpoint.revision(),
                format_version: checkpoint.format_version(),
                uncompressed_len: checkpoint.bytes().len() as u64,
                payload_digest: hash_bytes(&compressed_bytes).0,
                journal_head_digest: head.0,
            },
            compressed_bytes,
        })
    }
    fn limit(&self, len: u64) -> PersistenceResult<usize> {
        let cap = self.max_uncompressed_bytes.min(CAP);
        if len == 0 {
            return Err(PersistenceError::InvalidFormat);
        }
        if len > cap {
            return Err(PersistenceError::SizeLimit { limit_bytes: cap });
        }
        usize::try_from(len).map_err(|_| PersistenceError::InvalidFormat)
    }
    pub(crate) fn compress(&self, bytes: &[u8]) -> PersistenceResult<Vec<u8>> {
        self.limit(bytes.len() as u64)?;
        let frame = zstd::bulk::compress(bytes, self.compression_level).map_err(|source| {
            PersistenceError::Codec {
                source: Box::new(source),
            }
        })?;
        if frame.len() as u64 > CAP {
            return Err(PersistenceError::SizeLimit { limit_bytes: CAP });
        }
        Ok(frame)
    }
    pub(crate) fn decompress(
        &self,
        frame: &[u8],
        len: u64,
        digest: Digest,
    ) -> PersistenceResult<Vec<u8>> {
        let size = self.limit(len)?;
        if frame.len() as u64 > CAP {
            return Err(PersistenceError::SizeLimit { limit_bytes: CAP });
        }
        verify_hash(frame, digest)?;
        // Accept exactly one complete frame, with no ignored suffix.
        if zstd::zstd_safe::find_frame_compressed_size(frame).ok() != Some(frame.len()) {
            return Err(PersistenceError::InvalidFormat);
        }
        let bytes =
            zstd::bulk::decompress(frame, size).map_err(|_| PersistenceError::InvalidFormat)?;
        if bytes.len() != size {
            return Err(PersistenceError::InvalidFormat);
        }
        Ok(bytes)
    }
}

impl SnapshotCodec for CborZstdSnapshotCodec {
    fn encode(&self, checkpoint: &CommittedCheckpoint) -> PersistenceResult<EncodedSnapshot> {
        self.encode_at(checkpoint, Digest::ZERO)
    }
    fn decode(&self, snapshot: &EncodedSnapshot) -> PersistenceResult<RestoreImage> {
        let meta = snapshot.metadata();
        version(meta.format_version)?;
        let bytes = self.decompress(
            &snapshot.compressed_bytes,
            meta.uncompressed_len,
            Digest(meta.payload_digest),
        )?;
        Ok(RestoreImage {
            format_version: meta.format_version,
            revision: meta.revision,
            bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundary_and_corruption() -> PersistenceResult<()> {
        let codec = CborZstdSnapshotCodec {
            max_uncompressed_bytes: 32,
            ..Default::default()
        };
        let raw = [7u8; 32];
        let mut frame = codec.compress(&raw)?;
        let hash = hash_bytes(&frame);
        assert_eq!(codec.decompress(&frame, 32, hash)?, raw);
        assert!(codec.compress(&[0; 33]).is_err());
        assert!(codec.decompress(&frame, 33, hash).is_err());
        assert!(codec.decompress(&frame, 31, hash).is_err());
        assert!(codec.decompress(&frame, 32, Digest::ZERO).is_err());
        let short = &frame[..frame.len() - 1];
        assert!(codec.decompress(short, 32, hash_bytes(short)).is_err());
        frame.extend_from_within(..);
        assert!(codec.decompress(&frame, 32, hash_bytes(&frame)).is_err());
        Ok(())
    }
}
