//! Local single-device wallet (Rust `mid-issuer` + `kms-client`).

use std::collections::BTreeMap;

use kms_client::InMemoryDeviceSigner;
use mid_issuer::{
    bootstrap, build_mid_jwt, ClaimRequest, ClaimValue, EmbeddedVerificationMethod,
    IdentitySnapshot, RpRequest,
};
use mid_verify::{did_from_pubkey, multibase_from_pubkey};
use p256::ecdsa::SigningKey;
use rand_core::OsRng;
use sha2::{Digest, Sha256};

use crate::challenge::SignInChallenge;

#[derive(Debug, thiserror::Error)]
pub enum LocalWalletError {
    #[error(transparent)]
    Issuer(#[from] mid_issuer::MidIssuerError),
    #[error("seed does not derive a valid signing key; choose a different MATA_OEM_SIDECAR_MID_SEED")]
    SeedRejected,
}

/// In-memory genesis device for local sidecar nodes and factory signing.
pub struct LocalWallet {
    device_id: String,
    signing_key: SigningKey,
    did: String,
}

impl LocalWallet {
    pub fn generate(device_id: impl Into<String>) -> Result<Self, LocalWalletError> {
        let device_id = device_id.into();
        let signing_key = SigningKey::random(&mut OsRng);
        let did = did_from_pubkey(signing_key.verifying_key());
        Ok(LocalWallet {
            device_id,
            signing_key,
            did,
        })
    }

    pub fn from_seed(seed: &str, device_id: impl Into<String>) -> Result<Self, LocalWalletError> {
        let device_id = device_id.into();
        let mut hasher = Sha256::new();
        hasher.update(seed.as_bytes());
        hasher.update(b"-mata-oem-sidecar-local-wallet");
        let bytes: [u8; 32] = hasher.finalize().into();
        let signing_key =
            SigningKey::from_bytes(&bytes.into()).map_err(|_| LocalWalletError::SeedRejected)?;
        let did = did_from_pubkey(signing_key.verifying_key());
        Ok(LocalWallet {
            device_id,
            signing_key,
            did,
        })
    }

    pub fn did(&self) -> &str {
        &self.did
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn multibase(&self) -> String {
        multibase_from_pubkey(self.signing_key.verifying_key())
    }

    pub fn signer(&self) -> InMemoryDeviceSigner {
        InMemoryDeviceSigner::new(self.device_id.clone(), self.signing_key.clone())
    }

    pub(crate) fn issue_wire_token(
        &self,
        challenge: &SignInChallenge,
        iat: u64,
    ) -> Result<String, LocalWalletError> {
        let pubkey_mb = self.multibase();
        let signer = self.signer();
        let genesis = bootstrap::sign_genesis_roster(
            self.did.clone(),
            &self.device_id,
            pubkey_mb,
            iat.saturating_sub(1).max(1),
            &signer,
        );
        let vm = EmbeddedVerificationMethod {
            id: format!("{}#{}", self.did, self.device_id),
            vm_type: bootstrap::VM_TYPE_ECDSA_P256.into(),
            controller: self.did.clone(),
            public_key_multibase: self.multibase(),
        };
        let mut approved = BTreeMap::new();
        approved.insert(
            "name".into(),
            ClaimValue {
                value: serde_json::Value::String("mata-oem-sidecar-local".into()),
                attested_by: mid_issuer::AttestedBy::SelfAttested,
                verified_at_signup: None,
                computed_at: None,
                formula_version: None,
            },
        );
        let snapshot = IdentitySnapshot {
            did: self.did.clone(),
            genesis_roster: genesis,
            roster_chain: Vec::new(),
            current_verification_method: vm,
            approved_claims: approved,
        };
        let request = RpRequest {
            rp_origin: challenge.audience.clone(),
            nonce: challenge.nonce.clone(),
            claims: ClaimRequest {
                required: Vec::new(),
                optional: Vec::new(),
                custom: BTreeMap::new(),
            },
        };
        Ok(build_mid_jwt(&request, &snapshot, &signer, iat)?)
    }

    #[cfg(test)]
    pub fn issue_wire_token_for_test(
        &self,
        challenge: &SignInChallenge,
        iat: u64,
    ) -> Result<String, LocalWalletError> {
        self.issue_wire_token(challenge, iat)
    }
}
