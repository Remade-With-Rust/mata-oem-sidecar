//! Sidecar library. Vendor software talks to the daemon over localhost JSON.
//! This crate holds the runtime config; ops live in `hardware-deployer-api`.

#![forbid(unsafe_code)]

use hardware_deployer_core::{PairState, ProvenanceTier};
use hardware_deployer_identity::{GrantBook, TicketBook};
use hardware_deployer_store::{
    generate_box_device_id, generate_iroh_secret_hex, EdgeVault, LocalBoxRecord,
};

pub use hardware_deployer_api::{advertise, catalog, ping};
pub use hardware_deployer_core::{DEFAULT_PORT, RPC_ALPN, SERVICE_TYPE};

#[cfg(feature = "mesh")]
mod mesh_node;
#[cfg(feature = "mesh")]
pub use mesh_node::MeshNode;

pub const DEFAULT_BIND: &str = "127.0.0.1:4243";

pub struct SidecarRuntime {
    pub grants: GrantBook,
    pub tickets: TicketBook,
    pub db: EdgeVault,
    pub pair: PairState,
    pub provenance: ProvenanceTier,
    pub device_id: String,
}

impl SidecarRuntime {
    pub fn enroll_edge(&mut self, did: &str) -> Result<(), String> {
        self.grants.grant_edge(did);
        let caps = self.grants.export_caps(did);
        self.db
            .persist_did_grants(did, &caps)
            .map_err(|e| e.to_string())
    }

    pub fn ensure_local_box(&self) -> Result<LocalBoxRecord, String> {
        if let Some(rec) = self.db.load_local_box().map_err(|e| e.to_string())? {
            return Ok(rec);
        }
        let rec = LocalBoxRecord {
            device_id: self.device_id.clone(),
            iroh_secret_hex: generate_iroh_secret_hex().map_err(|e| e.to_string())?,
            pair: self.pair.clone(),
        };
        self.db.persist_local_box(&rec).map_err(|e| e.to_string())?;
        Ok(rec)
    }

    pub fn persist_local(&self) -> Result<(), String> {
        let mut rec = self.ensure_local_box()?;
        rec.device_id = self.device_id.clone();
        rec.pair = self.pair.clone();
        self.db.persist_local_box(&rec).map_err(|e| e.to_string())
    }

    pub fn handle_rpc(&mut self, bytes: &[u8], now: u64, allow_seed: bool) -> Vec<u8> {
        let device_id = self.device_id.clone();
        let provenance = self.provenance;
        hardware_deployer_api::process_rpc(
            bytes,
            &mut hardware_deployer_api::RpcCtx {
                grants: &mut self.grants,
                tickets: &mut self.tickets,
                db: &self.db,
                pair: &mut self.pair,
                provenance,
                device_id: &device_id,
                allow_seed,
            },
            now,
        )
    }

    pub fn from_env() -> Result<Self, String> {
        let db = EdgeVault::from_env().map_err(|e| e.to_string())?;
        let mut grants = GrantBook::new();
        for did in db.list_grant_dids().unwrap_or_default() {
            let caps = db.load_did_grants(&did).unwrap_or_default();
            grants.import_caps(&did, &caps);
        }
        let stored = db.load_local_box().ok().flatten();
        let env_id = std::env::var("MATA_OEM_SIDECAR_DEVICE_ID")
            .ok()
            .filter(|s| !s.is_empty());
        let device_id = env_id
            .or_else(|| stored.as_ref().map(|r| r.device_id.clone()))
            .unwrap_or_else(|| generate_box_device_id().unwrap_or_else(|_| "mata-oem-sidecar".into()));
        let pair = stored
            .as_ref()
            .map(|r| r.pair.clone())
            .unwrap_or(PairState::Ready);
        let runtime = Self {
            grants,
            tickets: TicketBook::new(),
            db,
            pair,
            provenance: ProvenanceTier::BestEffort,
            device_id,
        };
        let _ = runtime.ensure_local_box();
        let _ = runtime.persist_local();
        Ok(runtime)
    }
}

pub fn bind_addr() -> Result<std::net::SocketAddr, String> {
    std::env::var("MATA_OEM_SIDECAR_API_ADDR")
        .unwrap_or_else(|_| DEFAULT_BIND.into())
        .parse()
        .map_err(|e| format!("MATA_OEM_SIDECAR_API_ADDR: {e}"))
}

pub fn refuse_public_bind(addr: std::net::SocketAddr) -> Result<(), String> {
    if addr.ip().is_loopback() {
        return Ok(());
    }
    match std::env::var("MATA_OEM_SIDECAR_BIND_PUBLIC").ok().as_deref() {
        Some("1") => Ok(()),
        _ => Err(format!(
            "refusing non-loopback bind {addr}; set MATA_OEM_SIDECAR_BIND_PUBLIC=1 to allow"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    #[test]
    fn loopback_is_allowed() {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 4243);
        assert!(refuse_public_bind(addr).is_ok());
    }

    #[test]
    fn unpaired_boot_is_open() {
        let rt = SidecarRuntime::from_env().expect("runtime");
        assert_eq!(rt.pair.wire_tag(), "open");
        assert!(rt.device_id.contains('-'), "box_device_id should be a UUID for pair-client: {}", rt.device_id);
    }
}
