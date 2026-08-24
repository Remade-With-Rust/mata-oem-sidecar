//! Pairing state advertised on the wire. Tags match home-computer pair-client.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairState {
    /// Unpaired box, ready for the owner app. Wire tag `open` (pair-client).
    Ready,
    Paired { owner_did: String },
    Error { reason: String },
}

impl PairState {
    /// `pair_state` TXT value. Compatible with home-computer-pair-client tags.
    pub fn wire_tag(&self) -> &'static str {
        match self {
            Self::Ready => "open",
            Self::Paired { .. } => "paired",
            Self::Error { .. } => "error",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_is_open_on_the_wire() {
        assert_eq!(PairState::Ready.wire_tag(), "open");
    }
}
