//! DID shape + self-certifying bind (pubkey recoverable from the suffix).

use std::fmt;

use mid_verify::pubkey_from_did;
use serde::{Deserialize, Serialize};

/// A MATA DID string. Shape parse is for stored references; login requires
/// [`Did::parse_self_certifying`] or a verified mID session.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Did(String);

#[derive(Debug, thiserror::Error)]
pub enum DidError {
    #[error("DID must start with did:mata:")]
    WrongMethod,
    #[error("DID method-specific id is empty")]
    EmptyId,
    #[error("DID contains forbidden characters")]
    InvalidChar,
    #[error("DID is not self-certifying (pubkey not recoverable): {0}")]
    NotSelfCertifying(String),
}

impl Did {
    /// Parse shape only. Fail closed on method / charset. Does **not** prove
    /// key binding — do not use as sign-in.
    pub fn parse(raw: &str) -> Result<Self, DidError> {
        let trimmed = raw.trim();
        let rest = trimmed
            .strip_prefix("did:mata:")
            .ok_or(DidError::WrongMethod)?;
        if rest.is_empty() {
            return Err(DidError::EmptyId);
        }
        if !rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '-' || c == '_' || c == '.')
        {
            return Err(DidError::InvalidChar);
        }
        Ok(Did(trimmed.to_string()))
    }

    /// Require `did:mata:<base58btc-of-compressed-P-256-pubkey>` so the DID
    /// is bound to a recoverable key (mid-verify encoding).
    pub fn parse_self_certifying(raw: &str) -> Result<Self, DidError> {
        let did = Self::parse(raw)?;
        pubkey_from_did(did.as_str()).map_err(|e| DidError::NotSelfCertifying(e.to_string()))?;
        Ok(did)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Did {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_method() {
        assert!(matches!(Did::parse("did:web:x"), Err(DidError::WrongMethod)));
    }

    #[test]
    fn accepts_shape() {
        let did = Did::parse("did:mata:abcDEF-_.123").expect("shape");
        assert_eq!(did.as_str(), "did:mata:abcDEF-_.123");
    }
}
