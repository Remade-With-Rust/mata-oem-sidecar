//! Honest service catalog. Optional modules that are not compiled in are planned.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpDescriptor {
    pub service: &'static str,
    pub method: &'static str,
    pub path: &'static str,
    pub capability: &'static str,
    pub status: &'static str,
    pub backing: &'static str,
    pub name: &'static str,
}

fn op(
    service: &'static str,
    method: &'static str,
    path: &'static str,
    capability: &'static str,
    status: &'static str,
    backing: &'static str,
    name: &'static str,
) -> OpDescriptor {
    OpDescriptor {
        service,
        method,
        path,
        capability,
        status,
        backing,
        name,
    }
}

fn optional(
    feature_on: bool,
    service: &'static str,
    method: &'static str,
    path: &'static str,
    capability: &'static str,
    name: &'static str,
    backing_when_on: &'static str,
) -> OpDescriptor {
    if feature_on {
        op(
            service,
            method,
            path,
            capability,
            "preview",
            backing_when_on,
            name,
        )
    } else {
        op(service, method, path, capability, "planned", "", name)
    }
}

/// Every product capability an agent, CLI, or UI may call.
pub fn catalog() -> Vec<OpDescriptor> {
    vec![
        op(
            "health",
            "GET",
            "/v1/ping",
            "",
            "available",
            "hardware-deployer-api",
            "ping",
        ),
        op(
            "catalog",
            "GET",
            "/v1/catalog",
            "",
            "available",
            "hardware-deployer-api",
            "catalog",
        ),
        op(
            "catalog",
            "GET",
            "/v1/openapi",
            "",
            "available",
            "hardware-deployer-api",
            "openapi",
        ),
        op(
            "catalog",
            "GET",
            "/v1/resources",
            "",
            "available",
            "hardware-deployer-api",
            "listResources",
        ),
        op(
            "identity",
            "POST",
            "/v1/auth/nonce",
            "",
            "available",
            "hardware-deployer-identity",
            "nonce",
        ),
        op(
            "identity",
            "POST",
            "/v1/auth/signin",
            "",
            "available",
            "hardware-deployer-identity",
            "signin",
        ),
        op(
            "identity",
            "GET",
            "/v1/whoami",
            "edge:whoami",
            "available",
            "hardware-deployer-identity",
            "whoami",
        ),
        op(
            "edge",
            "GET",
            "/v1/status",
            "edge:status",
            "available",
            "hardware-deployer-api",
            "status",
        ),
        if cfg!(feature = "mesh") {
            op(
                "mesh",
                "GET",
                "/v1/mesh",
                "edge:pair",
                "available",
                "mata-oem-sidecar",
                "meshAdvertise",
            )
        } else {
            op(
                "mesh",
                "GET",
                "/v1/mesh",
                "edge:pair",
                "planned",
                "",
                "meshAdvertise",
            )
        },
        op(
            "factory",
            "POST",
            "/v1/factory/pack",
            "factory:pack",
            "available",
            "hardware-deployer-api",
            "packBundle",
        ),
        op(
            "factory",
            "POST",
            "/v1/factory/flash",
            "factory:flash",
            "available",
            "hardware-deployer-api",
            "flashImage",
        ),
        op(
            "factory",
            "POST",
            "/v1/factory/attest",
            "factory:attest",
            "available",
            "hardware-deployer-api",
            "attestUnit",
        ),
        if cfg!(feature = "compress") {
            op(
                "compress",
                "POST",
                "/v1/compress",
                "edge:pair",
                "available",
                "rusty_zstd",
                "compressBytes",
            )
        } else {
            op(
                "compress",
                "POST",
                "/v1/compress",
                "edge:pair",
                "planned",
                "",
                "compressBytes",
            )
        },
        optional(
            cfg!(feature = "media"),
            "media",
            "POST",
            "/v1/media/probe",
            "media:probe",
            "mediaProbe",
            "rff",
        ),
        optional(
            cfg!(feature = "vision"),
            "vision",
            "POST",
            "/v1/vision/detect",
            "vision:detect",
            "visionDetect",
            "ffai-diana",
        ),
        optional(
            cfg!(feature = "vision"),
            "vision",
            "POST",
            "/v1/vision/depth",
            "vision:depth",
            "visionDepth",
            "ffai-diana",
        ),
        optional(
            cfg!(feature = "ocr"),
            "ocr",
            "POST",
            "/v1/ocr/read",
            "ocr:read",
            "ocrRead",
            "ffai-carmenta",
        ),
        optional(
            cfg!(feature = "asr"),
            "asr",
            "POST",
            "/v1/asr/transcribe",
            "asr:transcribe",
            "asrTranscribe",
            "ffai-mercury",
        ),
        optional(
            cfg!(feature = "asr"),
            "asr",
            "POST",
            "/v1/asr/speak",
            "asr:speak",
            "asrSpeak",
            "ffai-mercury",
        ),
        optional(
            cfg!(feature = "vlm"),
            "vlm",
            "POST",
            "/v1/vlm/caption",
            "vlm:caption",
            "vlmCaption",
            "ffai-argus",
        ),
        // mistral.rs is the house LLM. Not a dep until this sidecar has a ChatEngine seam.
        op(
            "llm",
            "POST",
            "/v1/llm/chat",
            "llm:chat",
            "planned",
            "",
            "llmChat",
        ),
    ]
}

pub fn catalog_paths() -> Vec<&'static str> {
    let mut paths: Vec<_> = catalog().into_iter().map(|o| o.path).collect();
    paths.sort_unstable();
    paths.dedup();
    paths
}

pub fn openapi() -> serde_json::Value {
    let mut paths = serde_json::Map::new();
    for op in catalog() {
        let entry = paths
            .entry(op.path.to_string())
            .or_insert_with(|| serde_json::json!({}));
        entry[op.method.to_ascii_lowercase()] = serde_json::json!({
            "operationId": op.name,
            "x-mata-capability": op.capability,
            "x-mata-service": op.service,
            "x-mata-status": op.status,
            "x-mata-backing": op.backing,
        });
    }
    serde_json::json!({
        "openapi": "3.1.0",
        "info": {
            "title": "mata-oem-sidecar",
            "version": "0.1",
            "description": "OEM sidecar. Identity and mesh connectivity. Auth is Authorization: Bearer only."
        },
        "servers": [{ "url": "http://127.0.0.1:4243" }],
        "paths": paths,
        "components": {
            "securitySchemes": {
                "bearer": { "type": "http", "scheme": "bearer", "bearerFormat": "hex" }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn live_ops_name_a_path() {
        for op in catalog() {
            assert!(op.path.starts_with('/'), "{}", op.path);
            assert!(op.method == "GET" || op.method == "POST", "{}", op.method);
            assert!(!op.name.is_empty(), "{}", op.path);
            assert!(
                op.status == "available" || op.status == "preview" || op.status == "planned",
                "{}",
                op.status
            );
            if op.status == "available" {
                assert!(!op.backing.is_empty(), "live op {} has empty backing", op.path);
            }
            if op.status == "planned" {
                assert!(op.backing.is_empty(), "planned op {} named a backing crate", op.path);
            }
        }
    }

    #[test]
    fn catalog_is_the_openapi_source() {
        let spec = openapi();
        let names: BTreeSet<_> = catalog().into_iter().map(|o| o.name).collect();
        assert_eq!(names.len(), catalog().len(), "operationId must be unique");
        for op in catalog() {
            assert!(
                spec["paths"][op.path][op.method.to_ascii_lowercase()].is_object(),
                "{} {}",
                op.method,
                op.path
            );
        }
    }

    #[test]
    fn default_build_does_not_claim_optional_payloads() {
        assert_feature("mesh", cfg!(feature = "mesh"), "available");
        assert_feature("compress", cfg!(feature = "compress"), "available");
        assert_feature("media", cfg!(feature = "media"), "preview");
        assert_feature("vision", cfg!(feature = "vision"), "preview");
        assert_feature("ocr", cfg!(feature = "ocr"), "preview");
        assert_feature("asr", cfg!(feature = "asr"), "preview");
        assert_feature("vlm", cfg!(feature = "vlm"), "preview");
        let llm = catalog().into_iter().find(|o| o.service == "llm").unwrap();
        assert_eq!(llm.status, "planned");
        assert!(llm.backing.is_empty());
    }

    fn assert_feature(service: &str, on: bool, live_status: &str) {
        let op = catalog()
            .into_iter()
            .find(|o| o.service == service)
            .unwrap_or_else(|| panic!("missing {service}"));
        if on {
            assert_eq!(op.status, live_status, "{}", op.path);
            assert!(!op.backing.is_empty(), "{}", op.path);
        } else {
            assert_eq!(op.status, "planned", "{}", op.path);
            assert!(op.backing.is_empty(), "{}", op.path);
        }
    }
}
