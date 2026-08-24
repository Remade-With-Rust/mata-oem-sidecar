//! Identity seam: **MATA mID is the only sign-in**.

#![forbid(unsafe_code)]

mod challenge;
mod grants;
mod session;
mod signin;
mod tickets;
mod wallet;

pub use challenge::{begin_sign_in, default_rp_origin, now_unix, rp_authenticator, SignInChallenge};
pub use grants::{
    edge_pair, edge_status, edge_whoami, factory_attest, factory_flash, factory_pack, GrantBook,
};
pub use hardware_deployer_core::{Did, DidError};
pub use session::Session;
pub use signin::{complete_sign_in, sign_in_with_mata, AuthError, SignInResult};
pub use tickets::{SessionTicket, TicketBook};
pub use wallet::{LocalWallet, LocalWalletError};

pub use mata_cap::{authorize, ApiError, ApiRequest, Caller, Capability};
pub use mid_verify::{did_from_pubkey, multibase_from_pubkey};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mid_round_trip_signs_in() {
        let result = sign_in_with_mata("edge-test-device", Some("test-seed-a")).expect("sign-in");
        assert!(result.session.is_verified());
        let again = sign_in_with_mata("edge-test-device", Some("test-seed-a")).expect("again");
        assert_eq!(result.session.did.as_str(), again.session.did.as_str());
    }

    #[test]
    fn squat_token_audience_rejected() {
        let challenge = begin_sign_in("mata-oem-sidecar://local").expect("c");
        let wallet = LocalWallet::generate("d").expect("w");
        let other = begin_sign_in("https://evil.example").expect("other");
        let wire = wallet
            .issue_wire_token_for_test(&other, 1_716_700_000)
            .expect("mint");
        let err = signin::verify_wire_token_for_test(&wire, &challenge, 1_716_700_010).unwrap_err();
        assert!(matches!(err, AuthError::Rp(_)));
    }
}
