//! Edge capability names and the in-memory grant book.

use std::collections::BTreeMap;

use mata_cap::{Caller, Capability};

pub fn edge_status() -> Capability {
    Capability::new("edge", "status")
}

pub fn edge_pair() -> Capability {
    Capability::new("edge", "pair")
}

pub fn edge_whoami() -> Capability {
    Capability::new("edge", "whoami")
}

pub fn factory_pack() -> Capability {
    Capability::new("factory", "pack")
}

pub fn factory_flash() -> Capability {
    Capability::new("factory", "flash")
}

pub fn factory_attest() -> Capability {
    Capability::new("factory", "attest")
}

/// Per-DID grants. Per-entry: one DID, one grant list.
#[derive(Clone, Debug, Default)]
pub struct GrantBook {
    grants: BTreeMap<String, Vec<Capability>>,
}

impl GrantBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn grant(&mut self, did: &str, cap: Capability) {
        let list = self.grants.entry(did.to_string()).or_default();
        if !list.iter().any(|g| g == &cap) {
            list.push(cap);
        }
    }

    /// Owner of a paired edge box.
    pub fn grant_edge(&mut self, did: &str) {
        self.grant(did, edge_status());
        self.grant(did, edge_pair());
        self.grant(did, edge_whoami());
    }

    /// Factory / maker CLI. Never granted by a public client sign-in.
    pub fn grant_factory(&mut self, did: &str) {
        self.grant_edge(did);
        self.grant(did, factory_pack());
        self.grant(did, factory_flash());
        self.grant(did, factory_attest());
    }

    pub fn revoke(&mut self, did: &str) {
        self.grants.remove(did);
    }

    pub fn caller(&self, did: &str) -> Caller {
        Caller::new(
            did.to_string(),
            self.grants.get(did).cloned().unwrap_or_default(),
        )
    }

    pub fn is_known(&self, did: &str) -> bool {
        self.grants.contains_key(did)
    }

    pub fn known_dids(&self) -> impl Iterator<Item = &str> {
        self.grants.keys().map(String::as_str)
    }

    pub fn export_caps(&self, did: &str) -> Vec<String> {
        self.grants
            .get(did)
            .map(|caps| caps.iter().map(|c| c.as_str()).collect())
            .unwrap_or_default()
    }

    pub fn import_caps(&mut self, did: &str, caps: &[String]) {
        for raw in caps {
            if let Some((component, action)) = raw.split_once(':') {
                let action = action.split('@').next().unwrap_or(action);
                self.grant(did, Capability::new(component, action));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mata_cap::{authorize, ApiRequest};

    struct Status;
    impl ApiRequest for Status {
        fn required_capability(&self) -> Capability {
            edge_status()
        }
    }

    #[test]
    fn edge_can_status_stranger_cannot() {
        let mut book = GrantBook::new();
        book.grant_edge("did:mata:node");
        assert!(authorize(&book.caller("did:mata:node"), &Status).is_ok());
        assert!(authorize(&book.caller("did:mata:stranger"), &Status).is_err());
    }
}
