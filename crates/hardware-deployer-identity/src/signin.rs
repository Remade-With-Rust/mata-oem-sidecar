//! Complete mID sign-in via [`mid_signin`] (RP kit) + local mid-issuer (dev).

use hardware_deployer_core::{Did, DidError};
use mid_signin::{RpError, VerifyParams};

use crate::challenge::{
    begin_sign_in, default_rp_origin, now_unix, rp_authenticator, SignInChallenge,
};
use crate::session::Session;
use crate::wallet::{LocalWallet, LocalWalletError};

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(transparent)]
    Did(#[from] DidError),
    #[error(transparent)]
    Rp(#[from] RpError),
    #[error(transparent)]
    Wallet(#[from] LocalWalletError),
    #[error("audience must be non-empty")]
    BadAudience,
    #[error("system clock unavailable")]
    Clock,
    #[error("unsigned: complete MATA mID sign-in")]
    Unsigned,
}

#[derive(Debug, Clone)]
pub struct SignInResult {
    pub session: Session,
    pub wire: String,
    pub challenge_nonce: String,
    pub challenge_audience: String,
}

pub fn complete_sign_in(
    wire: &str,
    challenge: &SignInChallenge,
    now_unix_secs: u64,
) -> Result<SignInResult, AuthError> {
    let mut result = verify_wire_token(wire, challenge, now_unix_secs)?;
    result.wire = wire.trim().to_string();
    result.challenge_nonce = challenge.nonce.clone();
    result.challenge_audience = challenge.audience.clone();
    Ok(result)
}

/// Sign in with MATA mID using an on-node Rust mid-issuer device.
pub fn sign_in_with_mata(
    device_id: impl AsRef<str>,
    seed: Option<&str>,
) -> Result<SignInResult, AuthError> {
    let challenge = begin_sign_in(default_rp_origin())?;
    let iat = now_unix()?;
    let wallet = match seed {
        Some(s) if !s.trim().is_empty() => LocalWallet::from_seed(s, device_id.as_ref())?,
        _ => match std::env::var("MATA_OEM_SIDECAR_MID_SEED") {
            Ok(s) if !s.trim().is_empty() => LocalWallet::from_seed(&s, device_id.as_ref())?,
            _ => LocalWallet::generate(device_id.as_ref())?,
        },
    };
    let wire = wallet.issue_wire_token(&challenge, iat)?;
    let mut result = verify_wire_token(&wire, &challenge, iat.saturating_add(10))?;
    result.wire = wire;
    result.challenge_nonce = challenge.nonce.clone();
    result.challenge_audience = challenge.audience.clone();
    Ok(result)
}

fn verify_wire_token(
    wire: &str,
    challenge: &SignInChallenge,
    now_unix_secs: u64,
) -> Result<SignInResult, AuthError> {
    let wire = wire.trim();
    if wire.is_empty() {
        return Err(AuthError::Unsigned);
    }
    let params = VerifyParams::new(
        challenge.audience.clone(),
        challenge.nonce.clone(),
        now_unix_secs,
    );
    let rp = rp_authenticator().authenticate(wire, &params)?;
    let did = Did::parse_self_certifying(&rp.did)?;
    let session = Session::from_verified(
        did,
        rp.genesis_roster_hash,
        rp.current_version,
        rp.iat,
        rp.exp,
        rp.aud,
    );
    Ok(SignInResult {
        session,
        wire: String::new(),
        challenge_nonce: String::new(),
        challenge_audience: String::new(),
    })
}

#[cfg(test)]
pub(crate) fn verify_wire_token_for_test(
    wire: &str,
    challenge: &SignInChallenge,
    now_unix_secs: u64,
) -> Result<SignInResult, AuthError> {
    verify_wire_token(wire, challenge, now_unix_secs)
}
