//! Maker attribution. Fail closed on a spoofed maker DID.

use hardware_deployer_core::{BundleCid, ProvenanceTier, Serial};
use hardware_deployer_identity::{factory_attest, LocalWallet, Caller};
use hardware_deployer_store::CertifiedProfile;
use mata_sign::{sign_single_device, verify_statement, StatementInput, VerifyOptions};
use serde::{Deserialize, Serialize};

use crate::ops::{require, OpError};

const MANIFEST_CONTEXT: &str = "mata-oem-sidecar-maker-manifest";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MakerManifest {
    pub maker_did: String,
    pub model: String,
    pub serial: String,
    pub bundle_cid: String,
    pub profile_cid: String,
    pub ek_hash: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AttestInput<'a> {
    pub manifest: Option<&'a MakerManifest>,
    pub statement: Option<&'a str>,
    pub profile: Option<&'a CertifiedProfile>,
    pub now_unix: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttestResult {
    pub tier: ProvenanceTier,
}

pub fn sign_maker_manifest(
    wallet: &LocalWallet,
    manifest: &MakerManifest,
    iat: u64,
) -> Result<String, OpError> {
    if wallet.did() != manifest.maker_did {
        return Err(OpError::SpoofedMaker(
            "wallet DID does not match manifest maker_did".into(),
        ));
    }
    let bytes = serde_json::to_vec(manifest).map_err(|e| OpError::External(e.to_string()))?;
    let mut input = StatementInput::bytes(&bytes, "application/json");
    input.context = Some(MANIFEST_CONTEXT.into());
    let signer = wallet.signer();
    sign_single_device(
        wallet.did(),
        &wallet.multibase(),
        wallet.device_id(),
        &input,
        &signer,
        iat,
    )
    .map_err(|e| OpError::External(e.to_string()))
}

pub fn attest_unit(caller: &Caller, input: AttestInput<'_>) -> Result<AttestResult, OpError> {
    require(caller, factory_attest())?;
    match (input.manifest, input.statement) {
        (None, _) => Ok(AttestResult {
            tier: ProvenanceTier::BestEffort,
        }),
        (Some(_), None) => Err(OpError::SpoofedMaker("manifest without statement".into())),
        (Some(manifest), Some(statement)) => {
            Serial::parse(&manifest.serial).map_err(|e| OpError::External(e.to_string()))?;
            BundleCid::parse(&manifest.bundle_cid)
                .map_err(|e| OpError::External(e.to_string()))?;
            let bytes =
                serde_json::to_vec(manifest).map_err(|e| OpError::External(e.to_string()))?;
            let verified = verify_statement(
                statement,
                &VerifyOptions {
                    expected_context: Some(MANIFEST_CONTEXT.into()),
                    expected_nonce: None,
                    now_unix_secs: input.now_unix,
                    max_iat_skew_secs: 120,
                },
            )
            .map_err(|e| OpError::SpoofedMaker(e.to_string()))?;
            if verified.did != manifest.maker_did {
                return Err(OpError::SpoofedMaker(
                    "statement issuer is not manifest maker_did".into(),
                ));
            }
            if !verified.matches_content(&bytes) {
                return Err(OpError::SpoofedMaker("statement does not cover manifest".into()));
            }
            let ek_ok = match (input.profile, manifest.ek_hash.as_deref()) {
                (Some(profile), Some(ek)) => {
                    profile.maker_did == manifest.maker_did
                        && profile.model == manifest.model
                        && profile
                            .allowed_ek_hashes
                            .iter()
                            .any(|h| h.eq_ignore_ascii_case(ek))
                }
                _ => false,
            };
            Ok(AttestResult {
                tier: if ek_ok {
                    ProvenanceTier::Certified
                } else {
                    ProvenanceTier::BestEffort
                },
            })
        }
    }
}

/// Sidecar never claims Reference. That requires a MATA manufacturing TPM root.
pub fn refuse_reference_claim(tier: ProvenanceTier) -> Result<ProvenanceTier, OpError> {
    if tier == ProvenanceTier::Reference {
        return Err(OpError::Forbidden(
            "sidecar cannot claim provenance tier R".into(),
        ));
    }
    Ok(tier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hardware_deployer_identity::{now_unix, sign_in_with_mata, GrantBook};

    fn factory_caller() -> Caller {
        let signed = sign_in_with_mata("attest-node", Some("attest-seed")).unwrap();
        let mut grants = GrantBook::new();
        grants.grant_factory(signed.session.did.as_str());
        grants.caller(signed.session.did.as_str())
    }

    #[test]
    fn missing_manifest_is_best_effort() {
        let caller = factory_caller();
        let got = attest_unit(
            &caller,
            AttestInput {
                manifest: None,
                statement: None,
                profile: None,
                now_unix: now_unix().unwrap(),
            },
        )
        .unwrap();
        assert_eq!(got.tier, ProvenanceTier::BestEffort);
    }

    #[test]
    fn spoofed_maker_fails_closed() {
        let caller = factory_caller();
        let wallet = LocalWallet::from_seed("honest-maker", "maker").unwrap();
        let other = LocalWallet::from_seed("thief", "thief").unwrap();
        let manifest = MakerManifest {
            maker_did: other.did().to_string(),
            model: "nas-4bay".into(),
            serial: "SN-1".into(),
            bundle_cid: BundleCid::from_bytes(b"bundle").as_str().to_string(),
            profile_cid: BundleCid::from_bytes(b"profile").as_str().to_string(),
            ek_hash: Some("ek-aaa".into()),
        };
        let statement =
            sign_maker_manifest(&wallet, &manifest, now_unix().unwrap()).unwrap_err();
        assert!(matches!(statement, OpError::SpoofedMaker(_)));

        let honest = MakerManifest {
            maker_did: wallet.did().to_string(),
            ..manifest.clone()
        };
        let jws = sign_maker_manifest(&wallet, &honest, now_unix().unwrap()).unwrap();
        let spoofed = MakerManifest {
            maker_did: other.did().to_string(),
            ..honest.clone()
        };
        let err = attest_unit(
            &caller,
            AttestInput {
                manifest: Some(&spoofed),
                statement: Some(&jws),
                profile: None,
                now_unix: now_unix().unwrap(),
            },
        )
        .unwrap_err();
        assert!(matches!(err, OpError::SpoofedMaker(_)));
    }

    #[test]
    fn matching_ek_is_certified_mismatch_is_best_effort() {
        let caller = factory_caller();
        let wallet = LocalWallet::from_seed("certified-maker", "maker").unwrap();
        let cid = BundleCid::from_bytes(b"bundle");
        let profile_cid = BundleCid::from_bytes(b"profile");
        let manifest = MakerManifest {
            maker_did: wallet.did().to_string(),
            model: "nas-4bay".into(),
            serial: "SN-9".into(),
            bundle_cid: cid.as_str().to_string(),
            profile_cid: profile_cid.as_str().to_string(),
            ek_hash: Some("ek-good".into()),
        };
        let jws = sign_maker_manifest(&wallet, &manifest, now_unix().unwrap()).unwrap();
        let profile = CertifiedProfile {
            maker_did: wallet.did().to_string(),
            model: "nas-4bay".into(),
            allowed_ek_hashes: vec!["ek-good".into()],
        };
        let certified = attest_unit(
            &caller,
            AttestInput {
                manifest: Some(&manifest),
                statement: Some(&jws),
                profile: Some(&profile),
                now_unix: now_unix().unwrap(),
            },
        )
        .unwrap();
        assert_eq!(certified.tier, ProvenanceTier::Certified);

        let mismatch = MakerManifest {
            ek_hash: Some("ek-other".into()),
            ..manifest.clone()
        };
        let jws2 = sign_maker_manifest(&wallet, &mismatch, now_unix().unwrap()).unwrap();
        let best = attest_unit(
            &caller,
            AttestInput {
                manifest: Some(&mismatch),
                statement: Some(&jws2),
                profile: Some(&profile),
                now_unix: now_unix().unwrap(),
            },
        )
        .unwrap();
        assert_eq!(best.tier, ProvenanceTier::BestEffort);
        assert!(refuse_reference_claim(ProvenanceTier::Reference).is_err());
    }
}
