//! Typed identity and status ops.

use hardware_deployer_core::{CapabilityClass, PairState, ProvenanceTier};
use hardware_deployer_identity::{
    authorize, begin_sign_in, complete_sign_in, edge_status as cap_status,
    sign_in_with_mata, ApiRequest, AuthError, Caller, Capability, GrantBook, Session,
    SessionTicket, SignInChallenge, TicketBook,
};
use hardware_deployer_store::{EdgeVault, StoreError};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum OpError {
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("forbidden: missing grant for {0}")]
    Forbidden(String),
    #[error("unsigned: complete MATA mID sign-in")]
    Unsigned,
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("spoofed maker DID: {0}")]
    SpoofedMaker(String),
    #[error("{0}")]
    External(String),
}

struct Need(Capability);

impl ApiRequest for Need {
    fn required_capability(&self) -> Capability {
        self.0.clone()
    }
}

pub(crate) fn require(caller: &Caller, cap: Capability) -> Result<(), OpError> {
    authorize(caller, &Need(cap)).map_err(|e| OpError::Forbidden(e.to_string()))
}

pub fn ping() -> &'static str {
    "mata-oem-sidecar-ok"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedIn {
    pub did: String,
    pub roster_version: u64,
    pub audience: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

pub fn sign_in(device_id: &str, seed: Option<&str>) -> Result<SignedIn, OpError> {
    let result = sign_in_with_mata(device_id, seed)?;
    if !result.session.is_verified() {
        return Err(OpError::Unsigned);
    }
    Ok(SignedIn {
        did: result.session.did.as_str().to_string(),
        roster_version: result.session.roster_version,
        audience: result.session.audience,
        token: None,
    })
}

pub fn sign_in_session(
    device_id: &str,
    seed: Option<&str>,
    tickets: &mut TicketBook,
    now: u64,
) -> Result<SignedIn, OpError> {
    let result = sign_in_with_mata(device_id, seed)?;
    if !result.session.is_verified() {
        return Err(OpError::Unsigned);
    }
    let token = tickets.issue(&result.session, now)?;
    Ok(SignedIn {
        did: result.session.did.as_str().to_string(),
        roster_version: result.session.roster_version,
        audience: result.session.audience,
        token: Some(token),
    })
}

pub fn complete_wire_sign_in(
    wire: &str,
    challenge: &SignInChallenge,
    now: u64,
    tickets: &mut TicketBook,
) -> Result<SignedIn, OpError> {
    let result = complete_sign_in(wire, challenge, now)?;
    if !result.session.is_verified() {
        return Err(OpError::Unsigned);
    }
    let token = tickets.issue(&result.session, now)?;
    Ok(SignedIn {
        did: result.session.did.as_str().to_string(),
        roster_version: result.session.roster_version,
        audience: result.session.audience,
        token: Some(token),
    })
}

pub fn caller_from_authorization(
    authorization: Option<&str>,
    tickets: &TicketBook,
    grants: &GrantBook,
    now: u64,
) -> Result<Caller, OpError> {
    let ticket = resolve_ticket(authorization, tickets, now)?;
    if !grants.is_known(&ticket.did) {
        return Err(OpError::Forbidden(
            "identity is not enrolled — POST /v1/auth/signin first".into(),
        ));
    }
    Ok(grants.caller(&ticket.did))
}

pub fn resolve_ticket<'a>(
    authorization: Option<&str>,
    tickets: &'a TicketBook,
    now: u64,
) -> Result<&'a SessionTicket, OpError> {
    let header = authorization.unwrap_or("").trim();
    if header.is_empty() {
        return Err(OpError::Unsigned);
    }
    if header.to_ascii_lowercase().starts_with("mid-did ") {
        return Err(OpError::Forbidden(
            "DID header is not an authenticator; use Authorization: Bearer".into(),
        ));
    }
    let token = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(OpError::Unsigned)?;
    Ok(tickets.resolve(token, now)?)
}

pub fn apply_signed_in_grants(
    grants: &mut GrantBook,
    db: &EdgeVault,
    did: &str,
) -> Result<(), OpError> {
    grants.grant_edge(did);
    db.persist_did_grants(did, &grants.export_caps(did))?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhoAmI {
    pub did: String,
    pub verified: bool,
    pub can_status: bool,
    pub grants: Vec<String>,
}

pub fn whoami(session: &Session, grants: &GrantBook) -> Result<WhoAmI, OpError> {
    if !session.is_verified() {
        return Err(OpError::Unsigned);
    }
    Ok(who_from_did(session.did.as_str(), grants))
}

pub fn whoami_ticket(ticket: &SessionTicket, grants: &GrantBook) -> WhoAmI {
    who_from_did(&ticket.did, grants)
}

fn who_from_did(did: &str, grants: &GrantBook) -> WhoAmI {
    let caller = grants.caller(did);
    WhoAmI {
        did: did.to_string(),
        verified: true,
        can_status: caller.can(&cap_status()),
        grants: caller.grants.iter().map(|g| g.as_str()).collect(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusView {
    pub pair: PairState,
    pub provenance: ProvenanceTier,
    pub capability: CapabilityClass,
    pub maker_did: Option<String>,
    pub model: Option<String>,
    pub service_type: &'static str,
    pub bind: &'static str,
}

pub fn edge_status(caller: &Caller, pair: PairState, provenance: ProvenanceTier) -> Result<StatusView, OpError> {
    require(caller, cap_status())?;
    let mut capability = CapabilityClass::storage_only();
    capability.mesh = cfg!(feature = "mesh");
    Ok(StatusView {
        pair,
        provenance,
        capability,
        maker_did: std::env::var("MATA_OEM_SIDECAR_MAKER_DID").ok().filter(|s| !s.is_empty()),
        model: std::env::var("MATA_OEM_SIDECAR_MODEL").ok().filter(|s| !s.is_empty()),
        service_type: hardware_deployer_core::SERVICE_TYPE,
        bind: "127.0.0.1:4243",
    })
}

pub fn begin_nonce(audience: impl Into<String>) -> Result<SignInChallenge, OpError> {
    Ok(begin_sign_in(audience)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hardware_deployer_identity::now_unix;

    #[test]
    fn ping_is_stable() {
        assert_eq!(ping(), "mata-oem-sidecar-ok");
    }

    #[test]
    fn bearer_authorizes_mid_did_header_does_not() {
        let mut tickets = TicketBook::new();
        let mut grants = GrantBook::new();
        let now = now_unix().expect("clock");
        let signed = sign_in_session("edge-ticket", Some("phase1-ticket"), &mut tickets, now)
            .expect("issue");
        grants.grant_edge(signed.did.as_str());
        let token = signed.token.expect("token once");
        let bearer = format!("Bearer {token}");
        let caller =
            caller_from_authorization(Some(&bearer), &tickets, &grants, now).expect("bearer");
        assert_eq!(caller.did, signed.did);

        let stolen = format!("mid-did {}", signed.did);
        let err = caller_from_authorization(Some(&stolen), &tickets, &grants, now).unwrap_err();
        assert!(matches!(err, OpError::Forbidden(_)), "{err}");
        assert!(
            caller_from_authorization(Some("Bearer deadbeef"), &tickets, &grants, now).is_err()
        );
        assert!(caller_from_authorization(None, &tickets, &grants, now).is_err());
    }

    #[test]
    fn nonce_is_single_use() {
        let a = begin_nonce("mata-oem-sidecar://local").unwrap();
        let b = begin_nonce("mata-oem-sidecar://local").unwrap();
        assert_ne!(a.nonce, b.nonce);
    }
}
