//! Stable hash of *exact stored bytes*, with explicit domain separation.
use crate::{PersistenceError, PersistenceResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Digest(pub [u8; 32]);
impl Digest {
    pub const ZERO: Self = Self([0; 32]);
}

pub fn hash_bytes(bytes: &[u8]) -> Digest {
    Digest(*blake3::hash(bytes).as_bytes())
}

/// On-disk chain construction is fixed by bytes and revision, NOT by Debug/Hash or CBOR map order.
pub fn chain_hash(previous: Digest, revision: u64, encoded_record: &[u8]) -> Digest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"uoc-journal-chain-v1\0");
    hasher.update(&previous.0);
    hasher.update(&revision.to_le_bytes());
    hasher.update(&(encoded_record.len() as u64).to_le_bytes());
    hasher.update(encoded_record);
    Digest(*hasher.finalize().as_bytes())
}

pub fn verify_hash(bytes: &[u8], expected: Digest) -> PersistenceResult<()> {
    if hash_bytes(bytes) == expected {
        Ok(())
    } else {
        Err(PersistenceError::IntegrityMismatch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn digest_changes_with_record_and_revision() {
        let h = chain_hash(Digest::ZERO, 1, b"a");
        assert_ne!(h, chain_hash(Digest::ZERO, 2, b"a"));
        assert_ne!(h, chain_hash(Digest::ZERO, 1, b"b"));
        assert!(verify_hash(b"a", hash_bytes(b"a")).is_ok());
        assert!(matches!(
            verify_hash(b"b", hash_bytes(b"a")),
            Err(PersistenceError::IntegrityMismatch)
        ));
    }
}
