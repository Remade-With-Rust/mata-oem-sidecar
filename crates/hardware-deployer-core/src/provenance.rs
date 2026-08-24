//! Hardware-provenance tier. Orthogonal to capability class (Pre-req G).
//!
//! The sidecar never claims [`ProvenanceTier::Reference`] — that requires a
//! MATA manufacturing TPM root. Certified is earned by a signed maker profile
//! whose EK matches; everything else is BestEffort.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceTier {
    /// TPM EK chains to a MATA manufacturing root. Not emitted by this sidecar.
    Reference,
    /// Signed certified maker profile, EK match.
    Certified,
    /// Same software, honest "we don't know who built this."
    BestEffort,
}

impl ProvenanceTier {
    pub fn wire_tag(self) -> &'static str {
        match self {
            Self::Reference => "r",
            Self::Certified => "c",
            Self::BestEffort => "b",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_tags_match_home_computer() {
        assert_eq!(ProvenanceTier::Reference.wire_tag(), "r");
        assert_eq!(ProvenanceTier::Certified.wire_tag(), "c");
        assert_eq!(ProvenanceTier::BestEffort.wire_tag(), "b");
    }
}
