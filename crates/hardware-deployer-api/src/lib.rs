//! Typed ops. Every capability is an op before it is a package script.

#![forbid(unsafe_code)]

mod attest;
mod catalog;
mod factory;
mod mesh;
mod ops;
mod payload;
mod rpc;

pub use attest::{
    attest_unit, refuse_reference_claim, sign_maker_manifest, AttestInput, AttestResult,
    MakerManifest,
};
pub use catalog::{catalog, catalog_paths, openapi, OpDescriptor};
pub use factory::{flash_image, pack_bundle, FlashReceipt, PackedBundle};
pub use mesh::{advertise, mesh_txt, AdvertiseError, MeshAdvertisement, MeshLive};
pub use factory::write_bundle_sidecar;
pub use ops::{
    apply_signed_in_grants, begin_nonce, caller_from_authorization, complete_wire_sign_in,
    edge_status, ping, resolve_ticket, sign_in, sign_in_session, whoami, whoami_ticket, OpError,
    SignedIn, StatusView, WhoAmI,
};
pub use payload::{
    asr_probe, compress_bytes, compress_probe, decompress_bytes, deploy_resources, depth_probe,
    media_probe, ocr_probe, speak_probe, vision_probe, vlm_probe, DeployResource, PayloadProbe,
};
pub use rpc::{process_rpc, rpc_alpn_label, RpcCtx, RpcReply, RpcRequest, MAX_REQUEST_BYTES};
