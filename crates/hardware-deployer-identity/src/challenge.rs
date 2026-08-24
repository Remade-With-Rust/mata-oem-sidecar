//! Single-use sign-in challenge via [`mid_signin::Authenticator`].

use std::sync::OnceLock;

use mid_signin::Authenticator;
use serde::{Deserialize, Serialize};

use crate::signin::AuthError;

/// Process-local RP authenticator (in-memory nonce + genesis/rollback anchors).
pub fn rp_authenticator() -> &'static Authenticator {
    static AUTH: OnceLock<Authenticator> = OnceLock::new();
    AUTH.get_or_init(Authenticator::in_memory)
}

/// Default RP audience for local edge nodes.
pub fn default_rp_origin() -> String {
    std::env::var("MATA_OEM_SIDECAR_RP_ORIGIN").unwrap_or_else(|_| "mata-oem-sidecar://local".into())
}

/// Challenge handed to the MATA wallet / local mid-issuer device.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignInChallenge {
    pub audience: String,
    pub nonce: String,
    pub issued_at: u64,
}

/// Start MATA sign-in: mint a single-use nonce for this RP audience.
pub fn begin_sign_in(audience: impl Into<String>) -> Result<SignInChallenge, AuthError> {
    let audience = audience.into();
    if audience.trim().is_empty() {
        return Err(AuthError::BadAudience);
    }
    let issued_at = now_unix()?;
    let nonce = rp_authenticator().issue_nonce(issued_at)?;
    Ok(SignInChallenge {
        audience,
        nonce,
        issued_at,
    })
}

/// Unix seconds for RP challenges / mID `iat` checks.
pub fn now_unix() -> Result<u64, AuthError> {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| AuthError::Clock)
}
