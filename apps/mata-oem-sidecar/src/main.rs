//! mata-oem-sidecar HTTP JSON surface. Public API is JSON; ops live in `hardware-deployer-api`.

#![forbid(unsafe_code)]

#[global_allocator]
static ALLOC: hardware_deployer_alloc::Alloc = hardware_deployer_alloc::Alloc;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use hardware_deployer_api::{
    asr_probe, begin_nonce, catalog, catalog_paths, complete_wire_sign_in, compress_bytes,
    compress_probe, decompress_bytes, deploy_resources, depth_probe, edge_status, media_probe,
    ocr_probe, openapi, ping, resolve_ticket, sign_in_session, speak_probe, vision_probe, vlm_probe,
    whoami_ticket, MeshAdvertisement, OpError,
};
use hardware_deployer_identity::{default_rp_origin, now_unix};
use mata_oem_sidecar::{bind_addr, refuse_public_bind, SidecarRuntime};
use serde::Deserialize;
use tower_http::cors::CorsLayer;

struct AppState {
    inner: Arc<Mutex<SidecarRuntime>>,
    mesh: Option<MeshAdvertisement>,
    #[cfg(feature = "mesh")]
    _iroh: Option<mata_oem_sidecar::MeshNode>,
}

#[tokio::main]
async fn main() {
    let applied = hardware_deployer_alloc::configure(hardware_deployer_alloc::Profile::LongLived);
    if let Err(e) = run().await {
        eprintln!(
            "mata-oem-sidecar: {e} (alloc {} purge_delay={})",
            hardware_deployer_alloc::version(),
            applied.purge_delay
        );
        std::process::exit(1);
    }
}

fn cors_layer() -> CorsLayer {
    let origins = [
        HeaderValue::from_static("http://127.0.0.1:4243"),
        HeaderValue::from_static("http://localhost:4243"),
        HeaderValue::from_static("http://127.0.0.1:8080"),
        HeaderValue::from_static("http://localhost:8080"),
    ];
    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
}

fn seed_signin_allowed() -> bool {
    std::env::var("MATA_OEM_SIDECAR_ALLOW_SEED_SIGNIN").ok().as_deref() == Some("1")
}

async fn run() -> Result<(), String> {
    let runtime = SidecarRuntime::from_env()?;
    eprintln!(
        "mata-oem-sidecar unpaired boot pair_state={} device_id={}",
        runtime.pair.wire_tag(),
        runtime.device_id
    );
    let inner = Arc::new(Mutex::new(runtime));

    #[cfg(feature = "mesh")]
    let mesh_node = match mata_oem_sidecar::MeshNode::start(Arc::clone(&inner)).await {
        Ok(node) => Some(node),
        Err(e) => {
            eprintln!("mata-oem-sidecar: iroh start failed ({e}); HTTP still up");
            None
        }
    };
    #[cfg(not(feature = "mesh"))]
    let mesh_node: Option<()> = None;
    let _ = mesh_node.as_ref();

    let mesh = {
        let guard = inner.lock().map_err(|e| e.to_string())?;
        let live = {
            #[cfg(feature = "mesh")]
            {
                mesh_node.as_ref().map(|n| n.live.clone())
            }
            #[cfg(not(feature = "mesh"))]
            {
                None
            }
        };
        hardware_deployer_api::advertise(
            guard.pair.clone(),
            guard.provenance,
            hardware_deployer_core::CapabilityClass {
                storage: true,
                mesh: cfg!(feature = "mesh"),
                gpu: false,
                radio: false,
            },
            std::env::var("MATA_OEM_SIDECAR_MAKER_DID")
                .ok()
                .filter(|s| !s.is_empty())
                .as_deref(),
            std::env::var("MATA_OEM_SIDECAR_MODEL")
                .ok()
                .filter(|s| !s.is_empty())
                .as_deref(),
            &guard.device_id,
            live.as_ref(),
        )
        .ok()
    };

    let state = Arc::new(AppState {
        inner,
        mesh,
        #[cfg(feature = "mesh")]
        _iroh: mesh_node,
    });

    let app = Router::new()
        .route("/v1/ping", get(get_ping))
        .route("/v1/catalog", get(get_catalog))
        .route("/v1/openapi", get(get_openapi))
        .route("/v1/resources", get(get_resources))
        .route("/v1/auth/nonce", post(post_nonce))
        .route("/v1/auth/signin", post(post_signin))
        .route("/v1/whoami", get(get_whoami))
        .route("/v1/status", get(get_status))
        .route("/v1/mesh", get(get_mesh))
        .route("/v1/compress", post(post_compress))
        .route("/v1/media/probe", post(post_media_probe))
        .route("/v1/vision/detect", post(post_vision_probe))
        .route("/v1/vision/depth", post(post_depth_probe))
        .route("/v1/ocr/read", post(post_ocr_probe))
        .route("/v1/asr/transcribe", post(post_asr_probe))
        .route("/v1/asr/speak", post(post_speak_probe))
        .route("/v1/vlm/caption", post(post_vlm_probe))
        .layer(cors_layer())
        .with_state(state);

    let mounted: Vec<_> = catalog_paths();
    for need in [
        "/v1/ping",
        "/v1/catalog",
        "/v1/openapi",
        "/v1/resources",
        "/v1/auth/nonce",
        "/v1/auth/signin",
        "/v1/whoami",
        "/v1/status",
        "/v1/mesh",
        "/v1/compress",
        "/v1/media/probe",
        "/v1/vision/detect",
        "/v1/vision/depth",
        "/v1/ocr/read",
        "/v1/asr/transcribe",
        "/v1/asr/speak",
        "/v1/vlm/caption",
        "/v1/llm/chat",
    ] {
        if !mounted.iter().any(|p| *p == need) {
            return Err(format!("router missing catalog path {need}"));
        }
    }

    let addr: SocketAddr = bind_addr()?;
    refuse_public_bind(addr)?;

    eprintln!("mata-oem-sidecar listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("bind {addr}: {e}"))?;
    axum::serve(listener, app)
        .await
        .map_err(|e| format!("serve: {e}"))?;
    Ok(())
}

async fn get_ping() -> impl IntoResponse {
    Json(serde_json::json!({ "ping": ping() }))
}

async fn get_catalog() -> impl IntoResponse {
    Json(catalog())
}

async fn get_openapi() -> impl IntoResponse {
    Json(openapi())
}

async fn get_resources() -> impl IntoResponse {
    Json(deploy_resources())
}

async fn post_nonce() -> impl IntoResponse {
    match begin_nonce(default_rp_origin()) {
        Ok(c) => (StatusCode::OK, Json(c)).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct SignInBody {
    #[serde(default = "default_device")]
    device_id: String,
    #[serde(default)]
    seed: Option<String>,
    #[serde(default)]
    jwt: Option<String>,
    #[serde(default)]
    audience: Option<String>,
    #[serde(default)]
    nonce: Option<String>,
}

fn default_device() -> String {
    "mata-oem-sidecar".into()
}

async fn post_signin(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SignInBody>,
) -> impl IntoResponse {
    let now = match now_unix() {
        Ok(n) => n,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let mut inner = match state.inner.lock() {
        Ok(g) => g,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "runtime lock" })),
            )
                .into_response();
        }
    };

    let signed = if let Some(jwt) = body.jwt.as_deref().filter(|s| !s.is_empty()) {
        let audience = body
            .audience
            .clone()
            .unwrap_or_else(default_rp_origin);
        let nonce = match body.nonce.clone() {
            Some(n) if !n.is_empty() => n,
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "nonce required with jwt" })),
                )
                    .into_response();
            }
        };
        let challenge = hardware_deployer_identity::SignInChallenge {
            audience,
            nonce,
            issued_at: now,
        };
        complete_wire_sign_in(jwt, &challenge, now, &mut inner.tickets)
    } else {
        if body.seed.is_some() && !seed_signin_allowed() {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({
                    "error": "seed sign-in disabled; set MATA_OEM_SIDECAR_ALLOW_SEED_SIGNIN=1 for local nodes"
                })),
            )
                .into_response();
        }
        sign_in_session(&body.device_id, body.seed.as_deref(), &mut inner.tickets, now)
    };

    match signed {
        Ok(signed) => {
            let did = signed.did.clone();
            let _ = inner.enroll_edge(&did);
            let _ = inner.persist_local();
            (StatusCode::OK, Json(signed)).into_response()
        }
        Err(e) => (
            op_status(&e),
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn get_whoami(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let now = match now_unix() {
        Ok(n) => n,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let inner = match state.inner.lock() {
        Ok(g) => g,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "runtime lock" })),
            )
                .into_response();
        }
    };
    let header = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    match resolve_ticket(header, &inner.tickets, now) {
        Ok(ticket) => (StatusCode::OK, Json(whoami_ticket(ticket, &inner.grants))).into_response(),
        Err(e) => (
            op_status(&e),
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn get_status(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let now = match now_unix() {
        Ok(n) => n,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let inner = match state.inner.lock() {
        Ok(g) => g,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "runtime lock" })),
            )
                .into_response();
        }
    };
    let header = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    let caller = match hardware_deployer_api::caller_from_authorization(
        header,
        &inner.tickets,
        &inner.grants,
        now,
    ) {
        Ok(c) => c,
        Err(e) => {
            return (
                op_status(&e),
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    match edge_status(&caller, inner.pair.clone(), inner.provenance) {
        Ok(view) => (StatusCode::OK, Json(view)).into_response(),
        Err(e) => (
            op_status(&e),
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn get_mesh(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let mesh = catalog()
        .into_iter()
        .find(|o| o.path == "/v1/mesh")
        .expect("catalog");
    if mesh.status == "planned" {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({
                "error": "mesh feature is planned in this build",
                "status": mesh.status
            })),
        )
            .into_response();
    }
    match &state.mesh {
        Some(ad) => (StatusCode::OK, Json(ad.clone())).into_response(),
        None => (
            StatusCode::NOT_IMPLEMENTED,
            Json(serde_json::json!({ "error": "mesh endpoint is not bound" })),
        )
            .into_response(),
    }
}

fn catalog_status(path: &str) -> &'static str {
    catalog()
        .into_iter()
        .find(|o| o.path == path)
        .map(|o| o.status)
        .unwrap_or("planned")
}

fn planned_payload(path: &str) -> axum::response::Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({
            "error": format!("{path} is planned in this build"),
            "status": catalog_status(path)
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
struct CompressBody {
    #[serde(default)]
    hex: String,
    #[serde(default = "default_zstd_level")]
    level: i32,
    #[serde(default)]
    decompress: bool,
}

fn default_zstd_level() -> i32 {
    1
}

async fn post_compress(Json(body): Json<CompressBody>) -> impl IntoResponse {
    if catalog_status("/v1/compress") == "planned" {
        return planned_payload("/v1/compress");
    }
    if body.hex.is_empty() {
        return (StatusCode::OK, Json(compress_probe())).into_response();
    }
    let raw = match hex::decode(&body.hex) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let out = if body.decompress {
        decompress_bytes(&raw)
    } else {
        compress_bytes(&raw, body.level)
    };
    match out {
        Ok(bytes) => (
            StatusCode::OK,
            Json(serde_json::json!({ "hex": hex::encode(&bytes), "len": bytes.len() })),
        )
            .into_response(),
        Err(e) => (
            op_status(&e),
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct MediaProbeBody {
    #[serde(default)]
    path: Option<String>,
}

async fn post_media_probe(Json(body): Json<MediaProbeBody>) -> impl IntoResponse {
    if catalog_status("/v1/media/probe") == "planned" {
        return planned_payload("/v1/media/probe");
    }
    match media_probe(body.path.as_deref()) {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => (
            op_status(&e),
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn post_vision_probe() -> impl IntoResponse {
    if catalog_status("/v1/vision/detect") == "planned" {
        return planned_payload("/v1/vision/detect");
    }
    (StatusCode::OK, Json(vision_probe())).into_response()
}

async fn post_depth_probe() -> impl IntoResponse {
    if catalog_status("/v1/vision/depth") == "planned" {
        return planned_payload("/v1/vision/depth");
    }
    (StatusCode::OK, Json(depth_probe())).into_response()
}

async fn post_ocr_probe() -> impl IntoResponse {
    if catalog_status("/v1/ocr/read") == "planned" {
        return planned_payload("/v1/ocr/read");
    }
    (StatusCode::OK, Json(ocr_probe())).into_response()
}

async fn post_asr_probe() -> impl IntoResponse {
    if catalog_status("/v1/asr/transcribe") == "planned" {
        return planned_payload("/v1/asr/transcribe");
    }
    (StatusCode::OK, Json(asr_probe())).into_response()
}

async fn post_speak_probe() -> impl IntoResponse {
    if catalog_status("/v1/asr/speak") == "planned" {
        return planned_payload("/v1/asr/speak");
    }
    (StatusCode::OK, Json(speak_probe())).into_response()
}

async fn post_vlm_probe() -> impl IntoResponse {
    if catalog_status("/v1/vlm/caption") == "planned" {
        return planned_payload("/v1/vlm/caption");
    }
    (StatusCode::OK, Json(vlm_probe())).into_response()
}

fn op_status(err: &OpError) -> StatusCode {
    match err {
        OpError::Unsigned | OpError::Auth(_) => StatusCode::UNAUTHORIZED,
        OpError::Forbidden(_) | OpError::SpoofedMaker(_) => StatusCode::FORBIDDEN,
        OpError::Unsupported(_) => StatusCode::NOT_IMPLEMENTED,
        _ => StatusCode::BAD_REQUEST,
    }
}
