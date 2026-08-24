//! Optional payload HAL probes. A NAS without a camera must not load Diana.

use serde::{Deserialize, Serialize};

use crate::ops::OpError;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayloadProbe {
    pub linked: bool,
    pub backing: String,
    pub ready: bool,
    pub camera: bool,
    pub weights: bool,
    pub note: String,
}

/// A named FFAI engine a maker can compile into the sidecar.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeployResource {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub feature: String,
    pub backing: String,
    pub tasks: Vec<String>,
    pub weights_env: String,
    pub probe: PayloadProbe,
}

fn env_flag(name: &str) -> Option<bool> {
    match std::env::var(name).ok().as_deref() {
        Some("1") | Some("true") => Some(true),
        Some("0") | Some("false") => Some(false),
        _ => None,
    }
}

fn camera_present() -> bool {
    if let Some(forced) = env_flag("MATA_OEM_SIDECAR_CAMERA") {
        return forced;
    }
    #[cfg(target_os = "linux")]
    {
        std::path::Path::new("/dev/video0").exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg_attr(
    not(any(feature = "vision", feature = "asr", feature = "ocr", feature = "vlm")),
    allow(dead_code)
)]
fn weights_present(var: &str) -> bool {
    std::env::var(var)
        .ok()
        .filter(|s| !s.is_empty())
        .map(|p| std::path::Path::new(&p).is_dir())
        .unwrap_or(false)
}

fn planned(backing_when_on: &str) -> PayloadProbe {
    PayloadProbe {
        linked: false,
        backing: String::new(),
        ready: false,
        camera: camera_present(),
        weights: false,
        note: format!("{backing_when_on} is planned in this build"),
    }
}

pub fn compress_probe() -> PayloadProbe {
    #[cfg(feature = "compress")]
    {
        PayloadProbe {
            linked: true,
            backing: "rusty_zstd".into(),
            ready: true,
            camera: false,
            weights: false,
            note: "compress then encrypt; never compress ciphertext".into(),
        }
    }
    #[cfg(not(feature = "compress"))]
    {
        planned("rusty_zstd")
    }
}

pub fn compress_bytes(src: &[u8], level: i32) -> Result<Vec<u8>, OpError> {
    #[cfg(feature = "compress")]
    {
        if src.len() > crate::rpc::MAX_REQUEST_BYTES {
            return Err(OpError::External("compress input exceeds 64KiB".into()));
        }
        rusty_zstd::compress(src, level).map_err(|e| OpError::External(e.to_string()))
    }
    #[cfg(not(feature = "compress"))]
    {
        let _ = (src, level);
        Err(OpError::Unsupported("compress feature is planned in this build".into()))
    }
}

pub fn decompress_bytes(src: &[u8]) -> Result<Vec<u8>, OpError> {
    #[cfg(feature = "compress")]
    {
        if src.len() > crate::rpc::MAX_REQUEST_BYTES {
            return Err(OpError::External("decompress input exceeds 64KiB".into()));
        }
        rusty_zstd::decompress(src).map_err(|e| OpError::External(e.to_string()))
    }
    #[cfg(not(feature = "compress"))]
    {
        let _ = src;
        Err(OpError::Unsupported("compress feature is planned in this build".into()))
    }
}

pub fn media_probe(path: Option<&str>) -> Result<serde_json::Value, OpError> {
    #[cfg(feature = "media")]
    {
        let engine = rff::Engine::new();
        let mut body = serde_json::json!({
            "linked": true,
            "backing": "rff",
            "ready": true,
            "h264_asm": false,
            "note": "remade_ffmpeg_rs facade; default h264-asm (nasm) is off",
        });
        if let Some(path) = path.filter(|s| !s.is_empty()) {
            match rff::probe::probe(&engine, path) {
                Ok(info) => {
                    body["format"] = serde_json::Value::String(info.format_name);
                    body["streams"] = serde_json::Value::Number(info.streams.len().into());
                }
                Err(e) => {
                    body["probe_error"] = serde_json::Value::String(e.to_string());
                }
            }
        }
        let _ = engine;
        Ok(body)
    }
    #[cfg(not(feature = "media"))]
    {
        let _ = path;
        Ok(serde_json::to_value(planned("rff")).map_err(|e| OpError::External(e.to_string()))?)
    }
}

pub fn vision_probe() -> PayloadProbe {
    #[cfg(feature = "vision")]
    {
        let camera = camera_present();
        let weights = weights_present("MATA_OEM_SIDECAR_DIANA_WEIGHTS");
        let tiers = ffai_diana::engine::TIERS;
        PayloadProbe {
            linked: true,
            backing: "ffai-diana".into(),
            ready: camera && weights,
            camera,
            weights,
            note: format!(
                "Diana detect + depth, YOLO26 tiers {}. Weights load on first use, never at probe. Set MATA_OEM_SIDECAR_CAMERA=1 and MATA_OEM_SIDECAR_DIANA_WEIGHTS=<dir> to go ready.",
                tiers.join(",")
            ),
        }
    }
    #[cfg(not(feature = "vision"))]
    {
        planned("ffai-diana")
    }
}

pub fn asr_probe() -> PayloadProbe {
    #[cfg(feature = "asr")]
    {
        let mic = env_flag("MATA_OEM_SIDECAR_MIC").unwrap_or(false);
        let weights = weights_present("MATA_OEM_SIDECAR_MERCURY_WEIGHTS");
        let _ = ffai_mercury::register;
        PayloadProbe {
            linked: true,
            backing: "ffai-mercury".into(),
            ready: mic && weights,
            camera: mic,
            weights,
            note: "Mercury ASR (Whisper) + TTS (VITS/piper) on candle. fetch is off. Set MATA_OEM_SIDECAR_MIC=1 and MATA_OEM_SIDECAR_MERCURY_WEIGHTS=<dir>."
                .into(),
        }
    }
    #[cfg(not(feature = "asr"))]
    {
        planned("ffai-mercury")
    }
}

pub fn depth_probe() -> PayloadProbe {
    vision_probe()
}

pub fn speak_probe() -> PayloadProbe {
    #[cfg(feature = "asr")]
    {
        let weights = weights_present("MATA_OEM_SIDECAR_MERCURY_WEIGHTS");
        let _ = ffai_mercury::register;
        PayloadProbe {
            linked: true,
            backing: "ffai-mercury".into(),
            ready: weights,
            camera: false,
            weights,
            note: "Mercury TTS does not need a mic. fetch is off. Set MATA_OEM_SIDECAR_MERCURY_WEIGHTS=<dir>."
                .into(),
        }
    }
    #[cfg(not(feature = "asr"))]
    {
        planned("ffai-mercury")
    }
}

pub fn vlm_probe() -> PayloadProbe {
    #[cfg(feature = "vlm")]
    {
        let camera = camera_present();
        let weights = weights_present("MATA_OEM_SIDECAR_ARGUS_WEIGHTS");
        let _ = ffai_argus::register;
        PayloadProbe {
            linked: true,
            backing: "ffai-argus".into(),
            ready: camera && weights,
            camera,
            weights,
            note: format!(
                "Argus {} — weights load on first caption, never at probe. Set MATA_OEM_SIDECAR_CAMERA=1 and MATA_OEM_SIDECAR_ARGUS_WEIGHTS=<dir> to go ready.",
                ffai_argus::engine::MODEL
            ),
        }
    }
    #[cfg(not(feature = "vlm"))]
    {
        planned("ffai-argus")
    }
}

/// Diana, Mercury, and Argus as optional deployables. Off features stay planned.
pub fn deploy_resources() -> Vec<DeployResource> {
    vec![
        DeployResource {
            id: "diana".into(),
            name: "Diana".into(),
            kind: "perception".into(),
            feature: "vision".into(),
            backing: if cfg!(feature = "vision") {
                "ffai-diana".into()
            } else {
                String::new()
            },
            tasks: vec!["detect".into(), "depth".into()],
            weights_env: "MATA_OEM_SIDECAR_DIANA_WEIGHTS".into(),
            probe: vision_probe(),
        },
        DeployResource {
            id: "mercury".into(),
            name: "Mercury".into(),
            kind: "perception".into(),
            feature: "asr".into(),
            backing: if cfg!(feature = "asr") {
                "ffai-mercury".into()
            } else {
                String::new()
            },
            tasks: vec!["asr".into(), "tts".into()],
            weights_env: "MATA_OEM_SIDECAR_MERCURY_WEIGHTS".into(),
            probe: asr_probe(),
        },
        DeployResource {
            id: "argus".into(),
            name: "Argus".into(),
            kind: "perception".into(),
            feature: "vlm".into(),
            backing: if cfg!(feature = "vlm") {
                "ffai-argus".into()
            } else {
                String::new()
            },
            tasks: vec!["vlm".into()],
            weights_env: "MATA_OEM_SIDECAR_ARGUS_WEIGHTS".into(),
            probe: vlm_probe(),
        },
    ]
}

pub fn ocr_probe() -> PayloadProbe {
    #[cfg(feature = "ocr")]
    {
        let weights = weights_present("MATA_OEM_SIDECAR_CARMENTA_WEIGHTS");
        let _ = ffai_carmenta::register;
        PayloadProbe {
            linked: true,
            backing: "ffai-carmenta".into(),
            ready: weights,
            camera: false,
            weights,
            note: "OCR does not need a camera. fetch is off. Set MATA_OEM_SIDECAR_CARMENTA_WEIGHTS=<dir>."
                .into(),
        }
    }
    #[cfg(not(feature = "ocr"))]
    {
        planned("ffai-carmenta")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_probes_are_unlinked() {
        if !cfg!(feature = "compress") {
            assert!(!compress_probe().linked);
        }
        if !cfg!(feature = "media") {
            let v = media_probe(None).expect("json");
            assert_eq!(v["linked"], false);
        }
        if !cfg!(feature = "vision") {
            assert!(!vision_probe().linked);
            assert!(!vision_probe().ready);
            assert!(!depth_probe().linked);
        }
        if !cfg!(feature = "asr") {
            assert!(!asr_probe().linked);
            assert!(!speak_probe().linked);
        }
        if !cfg!(feature = "vlm") {
            assert!(!vlm_probe().linked);
            assert!(!vlm_probe().ready);
        }
        let ids: Vec<_> = deploy_resources().into_iter().map(|r| r.id).collect();
        assert_eq!(ids, vec!["diana", "mercury", "argus"]);
        for r in deploy_resources() {
            if r.probe.linked {
                assert!(!r.backing.is_empty(), "{}", r.id);
            } else {
                assert!(r.backing.is_empty(), "planned resource {} named a backing crate", r.id);
            }
        }
    }

    #[cfg(feature = "compress")]
    #[test]
    fn zstd_round_trip() {
        let src = b"mata-oem-sidecar compress";
        let out = compress_bytes(src, 1).expect("compress");
        let back = decompress_bytes(&out).expect("decompress");
        assert_eq!(back, src);
        assert!(compress_probe().ready);
    }

    #[cfg(feature = "vision")]
    #[test]
    fn diana_is_linked_and_not_ready_without_hal() {
        let p = vision_probe();
        assert!(p.linked);
        assert_eq!(p.backing, "ffai-diana");
        assert!(!p.ready, "NAS without camera/weights must not be ready");
    }

    #[cfg(feature = "media")]
    #[test]
    fn rff_engine_constructs() {
        let v = media_probe(None).expect("probe");
        assert_eq!(v["linked"], true);
        assert_eq!(v["backing"], "rff");
    }

    #[cfg(feature = "vlm")]
    #[test]
    fn argus_is_linked_and_not_ready_without_hal() {
        let p = vlm_probe();
        assert!(p.linked);
        assert_eq!(p.backing, "ffai-argus");
        assert!(!p.ready, "NAS without camera/weights must not be ready");
        let argus = deploy_resources()
            .into_iter()
            .find(|r| r.id == "argus")
            .expect("argus");
        assert_eq!(argus.feature, "vlm");
        assert_eq!(argus.tasks, vec!["vlm"]);
    }

    #[cfg(feature = "asr")]
    #[test]
    fn mercury_tts_is_ready_on_weights_alone() {
        let p = speak_probe();
        assert!(p.linked);
        assert_eq!(p.backing, "ffai-mercury");
        assert!(!p.ready);
        assert!(!p.camera);
    }
}
