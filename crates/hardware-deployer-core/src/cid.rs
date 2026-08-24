//! Content-addressed bundle identity. BLAKE is the mesh default; SHA-256 is
//! what we can compute with the house crypto stack without extra crates.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Hex-encoded SHA-256 of a sealed bundle.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BundleCid(String);

impl BundleCid {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let digest = Sha256::digest(bytes);
        BundleCid(hex::encode(digest))
    }

    pub fn parse(raw: &str) -> Result<Self, CidError> {
        let trimmed = raw.trim().to_ascii_lowercase();
        if trimmed.len() != 64 || !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(CidError::BadHex);
        }
        Ok(BundleCid(trimmed))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn matches(&self, bytes: &[u8]) -> bool {
        *self == Self::from_bytes(bytes)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CidError {
    #[error("bundle CID must be 64 lowercase hex characters")]
    BadHex,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_tamper() {
        let cid = BundleCid::from_bytes(b"mata-oem-sidecar-bundle");
        assert!(cid.matches(b"mata-oem-sidecar-bundle"));
        assert!(!cid.matches(b"tampered"));
        let parsed = BundleCid::parse(cid.as_str()).unwrap();
        assert_eq!(parsed, cid);
    }
}
