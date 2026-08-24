//! What the silicon can do. Detected, never a marketing SKU.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityClass {
    pub storage: bool,
    pub mesh: bool,
    pub gpu: bool,
    pub radio: bool,
}

impl CapabilityClass {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn storage_only() -> Self {
        Self {
            storage: true,
            ..Self::default()
        }
    }

    /// Wire form used in mDNS TXT `capability=` (pair-client field name).
    pub fn wire_tag(&self) -> String {
        let mut parts = Vec::new();
        if self.storage {
            parts.push("storage");
        }
        if self.mesh {
            parts.push("mesh");
        }
        if self.gpu {
            parts.push("gpu");
        }
        if self.radio {
            parts.push("radio");
        }
        if parts.is_empty() {
            "none".into()
        } else {
            parts.join("+")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_none() {
        assert_eq!(CapabilityClass::none().wire_tag(), "none");
    }

    #[test]
    fn storage_mesh() {
        let c = CapabilityClass {
            storage: true,
            mesh: true,
            gpu: false,
            radio: false,
        };
        assert_eq!(c.wire_tag(), "storage+mesh");
    }
}
