//! Maker, device, and unit serial — identifiers only, no product types.

use serde::{Deserialize, Serialize};

use crate::did::{Did, DidError};

/// A hardware maker's `did:mata`. Attribution rides this, not a vendor string.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MakerId(Did);

impl MakerId {
    pub fn parse(raw: &str) -> Result<Self, DidError> {
        Ok(MakerId(Did::parse(raw)?))
    }

    pub fn parse_self_certifying(raw: &str) -> Result<Self, DidError> {
        Ok(MakerId(Did::parse_self_certifying(raw)?))
    }

    pub fn from_did(did: Did) -> Self {
        MakerId(did)
    }

    pub fn did(&self) -> &Did {
        &self.0
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// Stable per-box identifier. Not a marketing SKU.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(String);

impl DeviceId {
    pub fn parse(raw: &str) -> Result<Self, IdError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(IdError::Empty);
        }
        if !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(IdError::InvalidChar);
        }
        Ok(DeviceId(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Factory serial. Per-unit; never a fleet blob key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Serial(String);

impl Serial {
    pub fn parse(raw: &str) -> Result<Self, IdError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(IdError::Empty);
        }
        if trimmed.len() > 128 {
            return Err(IdError::TooLong);
        }
        if !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(IdError::InvalidChar);
        }
        Ok(Serial(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, thiserror::Error)]
pub enum IdError {
    #[error("identifier is empty")]
    Empty,
    #[error("identifier contains forbidden characters")]
    InvalidChar,
    #[error("identifier is too long")]
    TooLong,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_rejects_empty() {
        assert!(Serial::parse("").is_err());
    }

    #[test]
    fn device_id_accepts_hyphen() {
        assert_eq!(DeviceId::parse("acme-nas-01").unwrap().as_str(), "acme-nas-01");
    }
}
