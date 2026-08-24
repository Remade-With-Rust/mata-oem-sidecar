//! Edge primitives. Speaks DIDs, CIDs, capabilities, and provenance.
//!
//! No allocator, no UI, no I/O policy. Litmus: a developer who has never heard
//! of a hardware maker can still use these types.

#![forbid(unsafe_code)]

pub mod capability;
pub mod cid;
pub mod did;
pub mod ids;
pub mod pair;
pub mod provenance;
pub mod wire;

pub use capability::CapabilityClass;
pub use cid::BundleCid;
pub use did::{Did, DidError};
pub use ids::{DeviceId, MakerId, Serial};
pub use pair::PairState;
pub use provenance::ProvenanceTier;
pub use wire::{
    DEFAULT_HOSTNAME, DEFAULT_INSTANCE_NAME, DEFAULT_PORT, MDNS_PROTOCOL, RPC_ALPN, SERVICE_TYPE,
    TXT_KIND,
};
