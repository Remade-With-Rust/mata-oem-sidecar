//! iroh endpoint for the OEM sidecar. One ALPN: JSON RPC matching localhost HTTP.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use hardware_deployer_api::{rpc_alpn_label, MeshLive, MAX_REQUEST_BYTES};
use hardware_deployer_core::RPC_ALPN;
use hardware_deployer_identity::now_unix;
use iroh::endpoint::{presets, Connection};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, SecretKey};

use crate::SidecarRuntime;

pub struct MeshNode {
    router: Router,
    pub live: MeshLive,
}

impl MeshNode {
    pub async fn start(runtime: Arc<Mutex<SidecarRuntime>>) -> Result<Self, String> {
        let secret_hex = {
            let inner = runtime.lock().map_err(|e| e.to_string())?;
            inner.ensure_local_box()?.iroh_secret_hex
        };
        let secret = secret_from_hex(&secret_hex)?;

        let ep = Endpoint::builder(presets::N0)
            .secret_key(secret)
            .alpns(vec![RPC_ALPN.to_vec()])
            .bind()
            .await
            .map_err(|e| format!("iroh bind: {e}"))?;

        let handler = SidecarRpcHandler {
            runtime: Arc::clone(&runtime),
        };
        let router = Router::builder(ep).accept(RPC_ALPN, handler).spawn();

        let _ = tokio::time::timeout(Duration::from_secs(3), router.endpoint().online()).await;

        let endpoint = router.endpoint();
        let addr = endpoint.addr();
        let live = MeshLive {
            iroh_node_id: endpoint.id().to_string(),
            iroh_endpoint_up: true,
            direct_addrs: addr.ip_addrs().map(|a| a.to_string()).collect(),
            relay_urls: addr.relay_urls().map(|u| u.to_string()).collect(),
        };
        eprintln!(
            "mata-oem-sidecar iroh {} alpn={} direct={:?}",
            live.iroh_node_id,
            rpc_alpn_label(),
            live.direct_addrs
        );
        Ok(Self { router, live })
    }

    pub fn endpoint_id(&self) -> String {
        self.router.endpoint().id().to_string()
    }
}

#[derive(Clone)]
struct SidecarRpcHandler {
    runtime: Arc<Mutex<SidecarRuntime>>,
}

impl std::fmt::Debug for SidecarRpcHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SidecarRpcHandler").finish_non_exhaustive()
    }
}

impl ProtocolHandler for SidecarRpcHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        handle_connection(conn, Arc::clone(&self.runtime)).await;
        Ok(())
    }
}

async fn handle_connection(conn: Connection, runtime: Arc<Mutex<SidecarRuntime>>) {
    let (mut send, mut recv) = match conn.accept_bi().await {
        Ok(streams) => streams,
        Err(_) => return,
    };
    let request_bytes = match recv.read_to_end(MAX_REQUEST_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => return,
    };
    let allow_seed = std::env::var("MATA_OEM_SIDECAR_ALLOW_SEED_SIGNIN").ok().as_deref() == Some("1");
    let reply = {
        let now = match now_unix() {
            Ok(n) => n,
            Err(_) => return,
        };
        let mut inner = match runtime.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let bytes = inner.handle_rpc(&request_bytes, now, allow_seed);
        let _ = inner.persist_local();
        bytes
    };
    let _ = send.write_all(&reply).await;
    let _ = send.finish();
}

fn secret_from_hex(hex_str: &str) -> Result<SecretKey, String> {
    let bytes = hex::decode(hex_str).map_err(|e| format!("iroh secret hex: {e}"))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "iroh secret must be 32 bytes".to_string())?;
    Ok(SecretKey::from_bytes(&arr))
}
