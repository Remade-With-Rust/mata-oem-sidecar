//! Factory and sidecar CLI. ShortLived rusty_alloc — this process exits.

#![forbid(unsafe_code)]

#[global_allocator]
static ALLOC: hardware_deployer_alloc::Alloc = hardware_deployer_alloc::Alloc;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use hardware_deployer_api::{
    asr_probe, advertise, attest_unit, catalog, compress_bytes, compress_probe, decompress_bytes,
    deploy_resources, depth_probe, flash_image, media_probe, ocr_probe, pack_bundle, ping, sign_in,
    speak_probe, vision_probe, vlm_probe, whoami, write_bundle_sidecar, AttestInput, MakerManifest,
};
use hardware_deployer_core::{BundleCid, CapabilityClass, PairState, ProvenanceTier};
use hardware_deployer_identity::{now_unix, sign_in_with_mata, GrantBook, LocalWallet};
use hardware_deployer_store::CertifiedProfile;

fn main() -> ExitCode {
    let applied = hardware_deployer_alloc::configure(hardware_deployer_alloc::Profile::ShortLived);
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!(
                "error: {e} (alloc {} purge_delay={})",
                hardware_deployer_alloc::version(),
                applied.purge_delay
            );
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "help".into());
    match cmd.as_str() {
        "ping" => {
            println!("{}", ping());
            Ok(())
        }
        "catalog" => {
            println!("{}", serde_json::to_string_pretty(&catalog()).map_err(|e| e.to_string())?);
            Ok(())
        }
        "resources" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&deploy_resources()).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "whoami" => {
            let seed = args.next();
            let signed = sign_in("mata-oem-sidecar-cli", seed.as_deref()).map_err(|e| e.to_string())?;
            let result =
                sign_in_with_mata("mata-oem-sidecar-cli", seed.as_deref()).map_err(|e| e.to_string())?;
            let mut grants = GrantBook::new();
            grants.grant_edge(signed.did.as_str());
            let who = whoami(&result.session, &grants).map_err(|e| e.to_string())?;
            println!(
                "{} verified={} can_status={} grants={}",
                who.did,
                who.verified,
                who.can_status,
                who.grants.join(",")
            );
            Ok(())
        }
        "status" => {
            let signed = sign_in_with_mata("mata-oem-sidecar-cli", Some("cli-status")).map_err(|e| e.to_string())?;
            let mut grants = GrantBook::new();
            grants.grant_edge(signed.session.did.as_str());
            let view = hardware_deployer_api::edge_status(
                &grants.caller(signed.session.did.as_str()),
                PairState::Ready,
                ProvenanceTier::BestEffort,
            )
            .map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&view).map_err(|e| e.to_string())?);
            Ok(())
        }
        "mesh" => {
            let ad = advertise(
                PairState::Ready,
                ProvenanceTier::BestEffort,
                CapabilityClass::storage_only(),
                env::var("MATA_OEM_SIDECAR_MAKER_DID").ok().as_deref(),
                env::var("MATA_OEM_SIDECAR_MODEL").ok().as_deref(),
                "cli",
                None,
            )
            .map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&ad).map_err(|e| e.to_string())?);
            Ok(())
        }
        "pack" => {
            let maker = args.next().ok_or_else(|| "usage: mhd pack <maker_did> <model> <file> [outdir]".to_string())?;
            let model = args.next().ok_or_else(|| "usage: mhd pack <maker_did> <model> <file> [outdir]".to_string())?;
            let file = args.next().ok_or_else(|| "usage: mhd pack <maker_did> <model> <file> [outdir]".to_string())?;
            let out = args.next().map(PathBuf::from);
            let payload = std::fs::read(&file).map_err(|e| e.to_string())?;
            let caller = factory_caller()?;
            let packed = pack_bundle(&caller, &maker, &model, &payload).map_err(|e| e.to_string())?;
            if let Some(dir) = out {
                write_bundle_sidecar(&dir, &packed, &payload).map_err(|e| e.to_string())?;
            }
            println!("{}", serde_json::to_string_pretty(&packed).map_err(|e| e.to_string())?);
            Ok(())
        }
        "flash" => {
            let image = args.next().ok_or_else(|| "usage: mhd flash <image> <dest> <serial>".to_string())?;
            let dest = args.next().ok_or_else(|| "usage: mhd flash <image> <dest> <serial>".to_string())?;
            let serial = args.next().ok_or_else(|| "usage: mhd flash <image> <dest> <serial>".to_string())?;
            let bytes = std::fs::read(&image).map_err(|e| e.to_string())?;
            let caller = factory_caller()?;
            let receipt = flash_image(&caller, &bytes, dest.as_ref(), &serial).map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())?);
            Ok(())
        }
        "attest" => attest_cmd(&mut args),
        "compress" => {
            if let Some(hex_in) = args.next() {
                let raw = hex::decode(&hex_in).map_err(|e| e.to_string())?;
                let out = compress_bytes(&raw, 1).map_err(|e| e.to_string())?;
                println!("{}", hex::encode(out));
            } else {
                println!("{}", serde_json::to_string_pretty(&compress_probe()).map_err(|e| e.to_string())?);
            }
            Ok(())
        }
        "decompress" => {
            let hex_in = args.next().ok_or_else(|| "usage: mhd decompress <hex>".to_string())?;
            let raw = hex::decode(&hex_in).map_err(|e| e.to_string())?;
            let out = decompress_bytes(&raw).map_err(|e| e.to_string())?;
            println!("{}", hex::encode(out));
            Ok(())
        }
        "probe" => {
            let kind = args.next().unwrap_or_else(|| "media".into());
            let json = match kind.as_str() {
                "media" => media_probe(args.next().as_deref()).map_err(|e| e.to_string())?,
                "vision" | "diana" => serde_json::to_value(vision_probe()).map_err(|e| e.to_string())?,
                "depth" => serde_json::to_value(depth_probe()).map_err(|e| e.to_string())?,
                "ocr" => serde_json::to_value(ocr_probe()).map_err(|e| e.to_string())?,
                "asr" | "mercury" => serde_json::to_value(asr_probe()).map_err(|e| e.to_string())?,
                "speak" | "tts" => serde_json::to_value(speak_probe()).map_err(|e| e.to_string())?,
                "vlm" | "argus" => serde_json::to_value(vlm_probe()).map_err(|e| e.to_string())?,
                other => {
                    return Err(format!(
                        "unknown probe {other}; try media|vision|depth|ocr|asr|speak|vlm"
                    ))
                }
            };
            println!("{}", serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?);
            Ok(())
        }
        "help" | "-h" | "--help" => {
            println!(
                "mhd ping | catalog | resources | whoami [seed] | status | mesh\n\
                 mhd compress [hex] | decompress <hex>\n\
                 mhd probe media [path] | vision | depth | ocr | asr | speak | vlm\n\
                 mhd pack <maker_did> <model> <file> [outdir]\n\
                 mhd flash <image> <dest> <serial>\n\
                 mhd attest missing | certified"
            );
            Ok(())
        }
        other => Err(format!("unknown command {other}; try mhd help")),
    }
}

fn factory_caller() -> Result<hardware_deployer_identity::Caller, String> {
    let signed = sign_in_with_mata("mhd-factory", Some("mhd-factory-seed")).map_err(|e| e.to_string())?;
    let mut grants = GrantBook::new();
    grants.grant_factory(signed.session.did.as_str());
    Ok(grants.caller(signed.session.did.as_str()))
}

fn attest_cmd(args: &mut impl Iterator<Item = String>) -> Result<(), String> {
    let mode = args.next().unwrap_or_else(|| "missing".into());
    let caller = factory_caller()?;
    let now = now_unix().map_err(|e| e.to_string())?;
    match mode.as_str() {
        "missing" => {
            let got = attest_unit(
                &caller,
                AttestInput {
                    manifest: None,
                    statement: None,
                    profile: None,
                    now_unix: now,
                },
            )
            .map_err(|e| e.to_string())?;
            println!("{}", got.tier.wire_tag());
            Ok(())
        }
        "certified" => {
            let wallet = LocalWallet::from_seed("cli-maker", "maker").map_err(|e| e.to_string())?;
            let cid = BundleCid::from_bytes(b"cli-bundle");
            let profile_cid = BundleCid::from_bytes(b"cli-profile");
            let manifest = MakerManifest {
                maker_did: wallet.did().to_string(),
                model: "nas-4bay".into(),
                serial: "SN-CLI".into(),
                bundle_cid: cid.as_str().to_string(),
                profile_cid: profile_cid.as_str().to_string(),
                ek_hash: Some("ek-good".into()),
            };
            let statement = hardware_deployer_api::sign_maker_manifest(&wallet, &manifest, now)
                .map_err(|e| e.to_string())?;
            let profile = CertifiedProfile {
                maker_did: wallet.did().to_string(),
                model: "nas-4bay".into(),
                allowed_ek_hashes: vec!["ek-good".into()],
            };
            let got = attest_unit(
                &caller,
                AttestInput {
                    manifest: Some(&manifest),
                    statement: Some(&statement),
                    profile: Some(&profile),
                    now_unix: now,
                },
            )
            .map_err(|e| e.to_string())?;
            println!("{}", got.tier.wire_tag());
            Ok(())
        }
        other => Err(format!("unknown attest mode {other}")),
    }
}
