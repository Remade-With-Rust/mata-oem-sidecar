//! mDNS / pairing wire constants. Distinct service type from Home Computer.

/// OEM sidecar advertisement. Home Computer uses `_mata-home._tcp.local.`
pub const SERVICE_TYPE: &str = "_mata-oem-sidecar._tcp.local.";
pub const DEFAULT_PORT: u16 = 4243;
pub const DEFAULT_HOSTNAME: &str = "mata-oem-sidecar.local.";
pub const DEFAULT_INSTANCE_NAME: &str = "MATA OEM Sidecar";
/// Pair-client `protocol` TXT.
pub const MDNS_PROTOCOL: &str = "1";
/// QUIC ALPN for the same JSON ops the localhost HTTP surface serves.
pub const RPC_ALPN: &[u8] = b"mata-oem-sidecar/rpc/1";
/// TXT `kind=` so a mixed Home Computer / OEM browse can tell the products apart.
pub const TXT_KIND: &str = "oem_sidecar";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_type_is_not_home_computer() {
        assert_ne!(SERVICE_TYPE, "_mata-home._tcp.local.");
        assert!(SERVICE_TYPE.starts_with("_mata-oem-sidecar."));
    }

    #[test]
    fn port_is_not_home_computer_ipc() {
        assert_eq!(DEFAULT_PORT, 4243);
    }

    #[test]
    fn rpc_alpn_is_not_home_computer_pair() {
        assert_ne!(RPC_ALPN, b"mata-home-computer/pair/1");
        assert_eq!(RPC_ALPN, b"mata-oem-sidecar/rpc/1");
    }
}
