//! JSON RPC over iroh. Same ops as localhost HTTP; transport is a bi-stream.

use hardware_deployer_core::PairState;
use hardware_deployer_identity::{default_rp_origin, GrantBook, TicketBook};
use hardware_deployer_store::EdgeVault;
use serde::{Deserialize, Serialize};

use crate::catalog::catalog;
use crate::ops::{
    apply_signed_in_grants, begin_nonce, complete_wire_sign_in, edge_status, ping,
    resolve_ticket, sign_in_session, whoami_ticket, OpError,
};

pub const MAX_REQUEST_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Deserialize)]
pub struct RpcRequest {
    pub op: String,
    #[serde(default)]
    pub jwt: Option<String>,
    #[serde(default)]
    pub nonce: Option<String>,
    #[serde(default)]
    pub audience: Option<String>,
    #[serde(default)]
    pub authorization: Option<String>,
    #[serde(default)]
    pub seed: Option<String>,
    #[serde(default)]
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RpcReply {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RpcReply {
    fn ok(body: serde_json::Value) -> Self {
        Self {
            ok: true,
            body: Some(body),
            error: None,
        }
    }

    fn err(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            body: None,
            error: Some(message.into()),
        }
    }
}

pub struct RpcCtx<'a> {
    pub grants: &'a mut GrantBook,
    pub tickets: &'a mut TicketBook,
    pub db: &'a EdgeVault,
    pub pair: &'a mut PairState,
    pub provenance: hardware_deployer_core::ProvenanceTier,
    pub device_id: &'a str,
    pub allow_seed: bool,
}

pub fn process_rpc(request_bytes: &[u8], ctx: &mut RpcCtx<'_>, now: u64) -> Vec<u8> {
    let reply = match serde_json::from_slice::<RpcRequest>(request_bytes) {
        Ok(req) => match dispatch(&req, ctx, now) {
            Ok(body) => RpcReply::ok(body),
            Err(e) => RpcReply::err(e.to_string()),
        },
        Err(e) => RpcReply::err(format!("malformed RpcRequest: {e}")),
    };
    serde_json::to_vec(&reply).unwrap_or_else(|e| {
        format!(r#"{{"ok":false,"error":"serialize RpcReply: {e}"}}"#).into_bytes()
    })
}

fn dispatch(req: &RpcRequest, ctx: &mut RpcCtx<'_>, now: u64) -> Result<serde_json::Value, OpError> {
    match req.op.as_str() {
        "ping" => Ok(serde_json::json!({ "ping": ping() })),
        "catalog" => Ok(serde_json::to_value(catalog()).map_err(|e| OpError::External(e.to_string()))?),
        "nonce" => {
            let audience = req
                .audience
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(default_rp_origin);
            let challenge = begin_nonce(audience)?;
            Ok(serde_json::to_value(challenge).map_err(|e| OpError::External(e.to_string()))?)
        }
        "signin" => {
            let signed = if let Some(jwt) = req.jwt.as_deref().filter(|s| !s.is_empty()) {
                let audience = req
                    .audience
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(default_rp_origin);
                let nonce = req
                    .nonce
                    .clone()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| OpError::External("nonce required with jwt".into()))?;
                let challenge = hardware_deployer_identity::SignInChallenge {
                    audience,
                    nonce,
                    issued_at: now,
                };
                complete_wire_sign_in(jwt, &challenge, now, ctx.tickets)?
            } else {
                if req.seed.is_some() && !ctx.allow_seed {
                    return Err(OpError::External(
                        "seed sign-in disabled; set MATA_OEM_SIDECAR_ALLOW_SEED_SIGNIN=1".into(),
                    ));
                }
                let device = req
                    .device_id
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(ctx.device_id);
                sign_in_session(device, req.seed.as_deref(), ctx.tickets, now)?
            };
            apply_signed_in_grants(ctx.grants, ctx.db, &signed.did)?;
            if matches!(ctx.pair, PairState::Ready) {
                *ctx.pair = PairState::Paired {
                    owner_did: signed.did.clone(),
                };
            }
            Ok(serde_json::to_value(signed).map_err(|e| OpError::External(e.to_string()))?)
        }
        "whoami" => {
            let ticket = resolve_ticket(req.authorization.as_deref(), ctx.tickets, now)?;
            Ok(serde_json::to_value(whoami_ticket(ticket, ctx.grants))
                .map_err(|e| OpError::External(e.to_string()))?)
        }
        "status" => {
            let caller = crate::ops::caller_from_authorization(
                req.authorization.as_deref(),
                ctx.tickets,
                ctx.grants,
                now,
            )?;
            let view = edge_status(&caller, ctx.pair.clone(), ctx.provenance)?;
            Ok(serde_json::to_value(view).map_err(|e| OpError::External(e.to_string()))?)
        }
        "compressBytes" => {
            Ok(serde_json::to_value(crate::compress_probe())
                .map_err(|e| OpError::External(e.to_string()))?)
        }
        "listResources" => Ok(serde_json::to_value(crate::deploy_resources())
            .map_err(|e| OpError::External(e.to_string()))?),
        "mediaProbe" => crate::media_probe(None),
        "visionDetect" => Ok(serde_json::to_value(crate::vision_probe())
            .map_err(|e| OpError::External(e.to_string()))?),
        "visionDepth" => Ok(serde_json::to_value(crate::depth_probe())
            .map_err(|e| OpError::External(e.to_string()))?),
        "ocrRead" => Ok(serde_json::to_value(crate::ocr_probe())
            .map_err(|e| OpError::External(e.to_string()))?),
        "asrTranscribe" => Ok(serde_json::to_value(crate::asr_probe())
            .map_err(|e| OpError::External(e.to_string()))?),
        "asrSpeak" => Ok(serde_json::to_value(crate::speak_probe())
            .map_err(|e| OpError::External(e.to_string()))?),
        "vlmCaption" => Ok(serde_json::to_value(crate::vlm_probe())
            .map_err(|e| OpError::External(e.to_string()))?),
        other => Err(OpError::Unsupported(format!("unknown op {other}"))),
    }
}

pub fn rpc_alpn_label() -> &'static str {
    match std::str::from_utf8(hardware_deployer_core::RPC_ALPN) {
        Ok(s) => s,
        Err(_) => "mata-oem-sidecar/rpc/1",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hardware_deployer_core::ProvenanceTier;
    use hardware_deployer_identity::now_unix;
    use hardware_deployer_store::EdgeVault;

    fn ctx_parts() -> (GrantBook, TicketBook, EdgeVault, PairState) {
        (
            GrantBook::new(),
            TicketBook::new(),
            EdgeVault::ephemeral().expect("vault"),
            PairState::Ready,
        )
    }

    #[test]
    fn ping_over_rpc_matches_http_op() {
        let (mut grants, mut tickets, db, mut pair) = ctx_parts();
        let mut ctx = RpcCtx {
            grants: &mut grants,
            tickets: &mut tickets,
            db: &db,
            pair: &mut pair,
            provenance: ProvenanceTier::BestEffort,
            device_id: "rpc-test",
            allow_seed: true,
        };
        let now = now_unix().expect("clock");
        let bytes = process_rpc(br#"{"op":"ping"}"#, &mut ctx, now);
        let reply: RpcReply = serde_json::from_slice(&bytes).expect("reply");
        assert!(reply.ok);
        assert_eq!(
            reply.body.unwrap()["ping"].as_str(),
            Some(ping())
        );
        assert_eq!(*ctx.pair, PairState::Ready);
    }

    #[test]
    fn nonce_signin_whoami_pairs_the_box() {
        let (mut grants, mut tickets, db, mut pair) = ctx_parts();
        let mut ctx = RpcCtx {
            grants: &mut grants,
            tickets: &mut tickets,
            db: &db,
            pair: &mut pair,
            provenance: ProvenanceTier::BestEffort,
            device_id: "rpc-test",
            allow_seed: true,
        };
        let now = now_unix().expect("clock");
        let signin = process_rpc(
            br#"{"op":"signin","seed":"rpc-seed-a","device_id":"rpc-test"}"#,
            &mut ctx,
            now,
        );
        let reply: RpcReply = serde_json::from_slice(&signin).expect("signin");
        assert!(reply.ok, "{reply:?}");
        let token = reply.body.unwrap()["token"].as_str().unwrap().to_string();
        assert!(matches!(ctx.pair, PairState::Paired { .. }));

        let who = process_rpc(
            &serde_json::to_vec(&serde_json::json!({
                "op": "whoami",
                "authorization": format!("Bearer {token}")
            }))
            .unwrap(),
            &mut ctx,
            now,
        );
        let who: RpcReply = serde_json::from_slice(&who).expect("whoami");
        assert!(who.ok);
        assert_eq!(who.body.unwrap()["verified"], true);
    }

    #[test]
    fn unknown_op_is_unsupported() {
        let (mut grants, mut tickets, db, mut pair) = ctx_parts();
        let mut ctx = RpcCtx {
            grants: &mut grants,
            tickets: &mut tickets,
            db: &db,
            pair: &mut pair,
            provenance: ProvenanceTier::BestEffort,
            device_id: "rpc-test",
            allow_seed: false,
        };
        let bytes = process_rpc(br#"{"op":"explode"}"#, &mut ctx, 1);
        let reply: RpcReply = serde_json::from_slice(&bytes).unwrap();
        assert!(!reply.ok);
        assert!(reply.error.unwrap().contains("unknown op"));
    }

    #[test]
    fn catalog_paths_include_live_ops() {
        let names: Vec<_> = catalog().into_iter().map(|o| o.name).collect();
        assert!(names.contains(&"ping"));
        assert!(names.contains(&"signin"));
        assert!(names.contains(&"listResources"));
    }
}
