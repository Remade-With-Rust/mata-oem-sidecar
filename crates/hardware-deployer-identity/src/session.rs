//! Verified session — only created after mid-verify succeeds.

use serde::{Deserialize, Serialize};

use hardware_deployer_core::Did;

/// Signed-in session. Always backed by a verified mID response.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub did: Did,
    pub genesis_roster_hash_hex: String,
    pub roster_version: u64,
    pub iat: u64,
    pub exp: u64,
    pub audience: String,
    verified: bool,
}

impl Session {
    pub(crate) fn from_verified(
        did: Did,
        genesis_roster_hash: [u8; 32],
        roster_version: u64,
        iat: u64,
        exp: u64,
        audience: String,
    ) -> Self {
        Session {
            did,
            genesis_roster_hash_hex: hex32(genesis_roster_hash),
            roster_version,
            iat,
            exp,
            audience,
            verified: true,
        }
    }

    pub fn is_verified(&self) -> bool {
        self.verified
    }
}

fn hex32(bytes: [u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
