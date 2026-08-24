//! Mesh advertise. Linux + `mesh` feature registers mDNS; everyone else
//! still returns the TXT record. `iroh_node_id` is the live endpoint id when
//! the daemon bound iroh — never a hash placeholder.

use std::collections::HashMap;

use hardware_deployer_core::{
    CapabilityClass, PairState, ProvenanceTier, DEFAULT_HOSTNAME, DEFAULT_INSTANCE_NAME,
    DEFAULT_PORT, MDNS_PROTOCOL, SERVICE_TYPE, TXT_KIND,
};
use serde::{Deserialize, Serialize};

use crate::ops::OpError;
use crate::rpc::rpc_alpn_label;

#[derive(Debug, thiserror::Error)]
pub enum AdvertiseError {
    #[error("mesh is unsupported on this target")]
    Unsupported,
    #[error("{0}")]
    Runtime(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MeshAdvertisement {
    pub service_type: String,
    pub instance_name: String,
    pub hostname: String,
    pub port: u16,
    pub txt: HashMap<String, String>,
}

/// Live iroh snapshot stuffed into TXT. Absent = `iroh_endpoint=down` and
/// no `iroh_node_id` field (the owner app then knows the box is not dialable).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshLive {
    pub iroh_node_id: String,
    pub iroh_endpoint_up: bool,
    pub direct_addrs: Vec<String>,
    pub relay_urls: Vec<String>,
}

/// TXT map compatible with home-computer-pair-client field names, plus maker keys.
pub fn mesh_txt(
    pair: &PairState,
    provenance: ProvenanceTier,
    capability: &CapabilityClass,
    maker_did: Option<&str>,
    model: Option<&str>,
    device_id: &str,
    daemon_version: &str,
    live: Option<&MeshLive>,
) -> HashMap<String, String> {
    let mut txt = HashMap::new();
    txt.insert("version".into(), daemon_version.into());
    txt.insert("protocol".into(), MDNS_PROTOCOL.into());
    txt.insert("kind".into(), TXT_KIND.into());
    txt.insert("sku".into(), "best_effort".into());
    txt.insert("tier".into(), provenance.wire_tag().into());
    txt.insert("capability".into(), capability.wire_tag());
    txt.insert("pair_state".into(), pair.wire_tag().into());
    txt.insert("box_device_id".into(), device_id.into());
    txt.insert("iroh_alpns".into(), rpc_alpn_label().into());
    match live {
        Some(live) if live.iroh_endpoint_up && !live.iroh_node_id.is_empty() => {
            txt.insert("iroh_node_id".into(), live.iroh_node_id.clone());
            txt.insert("iroh_endpoint".into(), "up".into());
            if !live.direct_addrs.is_empty() {
                txt.insert("iroh_direct".into(), live.direct_addrs.join(","));
            }
            if !live.relay_urls.is_empty() {
                txt.insert("iroh_relay".into(), live.relay_urls.join(","));
            }
        }
        _ => {
            txt.insert("iroh_endpoint".into(), "down".into());
        }
    }
    if let Some(did) = maker_did {
        txt.insert("maker_did".into(), did.into());
    }
    if let Some(model) = model {
        txt.insert("model".into(), model.into());
    }
    txt
}

pub fn advertise(
    pair: PairState,
    provenance: ProvenanceTier,
    capability: CapabilityClass,
    maker_did: Option<&str>,
    model: Option<&str>,
    device_id: &str,
    live: Option<&MeshLive>,
) -> Result<MeshAdvertisement, AdvertiseError> {
    let txt = mesh_txt(
        &pair,
        provenance,
        &capability,
        maker_did,
        model,
        device_id,
        env!("CARGO_PKG_VERSION"),
        live,
    );
    let info = MeshAdvertisement {
        service_type: SERVICE_TYPE.into(),
        instance_name: DEFAULT_INSTANCE_NAME.into(),
        hostname: DEFAULT_HOSTNAME.into(),
        port: DEFAULT_PORT,
        txt,
    };
    register_mdns(&info)?;
    Ok(info)
}

#[cfg(all(target_os = "linux", feature = "mesh"))]
fn register_mdns(info: &MeshAdvertisement) -> Result<(), AdvertiseError> {
    use mdns_sd::{ServiceDaemon, ServiceInfo};

    let daemon = ServiceDaemon::new().map_err(|e| AdvertiseError::Runtime(e.to_string()))?;
    let service = ServiceInfo::new(
        SERVICE_TYPE,
        &info.instance_name,
        DEFAULT_HOSTNAME,
        "",
        DEFAULT_PORT,
        info.txt.clone(),
    )
    .map_err(|e| AdvertiseError::Runtime(e.to_string()))?
    .enable_addr_auto();
    daemon
        .register(service)
        .map_err(|e| AdvertiseError::Runtime(e.to_string()))?;
    std::mem::forget(daemon);
    Ok(())
}

#[cfg(not(all(target_os = "linux", feature = "mesh")))]
fn register_mdns(_info: &MeshAdvertisement) -> Result<(), AdvertiseError> {
    Ok(())
}

impl From<AdvertiseError> for OpError {
    fn from(e: AdvertiseError) -> Self {
        match e {
            AdvertiseError::Unsupported => OpError::Unsupported(e.to_string()),
            AdvertiseError::Runtime(s) => OpError::External(s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txt_uses_pair_client_keys() {
        let txt = mesh_txt(
            &PairState::Ready,
            ProvenanceTier::BestEffort,
            &CapabilityClass::storage_only(),
            Some("did:mata:acme"),
            Some("nas-4bay"),
            "box-1",
            "0.1.0",
            None,
        );
        assert_eq!(txt.get("protocol").map(String::as_str), Some("1"));
        assert_eq!(txt.get("pair_state").map(String::as_str), Some("open"));
        assert_eq!(txt.get("tier").map(String::as_str), Some("b"));
        assert_eq!(txt.get("kind").map(String::as_str), Some("oem_sidecar"));
        assert_eq!(txt.get("maker_did").map(String::as_str), Some("did:mata:acme"));
        assert_eq!(txt.get("iroh_endpoint").map(String::as_str), Some("down"));
        assert!(!txt.contains_key("iroh_node_id"));
    }

    #[test]
    fn live_endpoint_publishes_real_node_id() {
        let live = MeshLive {
            iroh_node_id: "abc123def".into(),
            iroh_endpoint_up: true,
            direct_addrs: vec!["192.168.1.9:4243".into()],
            relay_urls: vec![],
        };
        let txt = mesh_txt(
            &PairState::Ready,
            ProvenanceTier::BestEffort,
            &CapabilityClass::storage_only(),
            None,
            None,
            "box-1",
            "0.1.0",
            Some(&live),
        );
        assert_eq!(txt.get("iroh_node_id").map(String::as_str), Some("abc123def"));
        assert_eq!(txt.get("iroh_endpoint").map(String::as_str), Some("up"));
        assert_eq!(
            txt.get("iroh_direct").map(String::as_str),
            Some("192.168.1.9:4243")
        );
    }

    #[test]
    fn advertise_without_mesh_feature_returns_the_record() {
        let ad = advertise(
            PairState::Ready,
            ProvenanceTier::BestEffort,
            CapabilityClass::storage_only(),
            None,
            None,
            "box-1",
            None,
        )
        .expect("record");
        assert_eq!(ad.service_type, SERVICE_TYPE);
        assert_eq!(ad.port, 4243);
        assert_eq!(ad.txt.get("pair_state").map(String::as_str), Some("open"));
    }
}
