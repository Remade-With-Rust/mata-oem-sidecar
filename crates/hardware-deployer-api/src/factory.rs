//! Factory pack / flash ops. Makers using the sidecar never run mata-install.

use std::path::{Path, PathBuf};

use hardware_deployer_core::BundleCid;
use hardware_deployer_identity::{factory_flash, factory_pack, Caller};
use serde::{Deserialize, Serialize};

use crate::ops::{require, OpError};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackedBundle {
    pub cid: String,
    pub maker_did: String,
    pub model: String,
    pub bytes: usize,
}

pub fn pack_bundle(
    caller: &Caller,
    maker_did: &str,
    model: &str,
    payload: &[u8],
) -> Result<PackedBundle, OpError> {
    require(caller, factory_pack())?;
    if maker_did.trim().is_empty() || model.trim().is_empty() {
        return Err(OpError::External("maker_did and model are required".into()));
    }
    let cid = BundleCid::from_bytes(payload);
    Ok(PackedBundle {
        cid: cid.as_str().to_string(),
        maker_did: maker_did.trim().to_string(),
        model: model.trim().to_string(),
        bytes: payload.len(),
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FlashReceipt {
    pub dest: String,
    pub cid: String,
    pub serial: String,
    pub bytes: usize,
}

pub fn flash_image(
    caller: &Caller,
    image: &[u8],
    dest: &Path,
    serial: &str,
) -> Result<FlashReceipt, OpError> {
    require(caller, factory_flash())?;
    refuse_system_disk(dest)?;
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| OpError::External(e.to_string()))?;
        }
    }
    std::fs::write(dest, image).map_err(|e| OpError::External(e.to_string()))?;
    let cid = BundleCid::from_bytes(image);
    Ok(FlashReceipt {
        dest: dest.display().to_string(),
        cid: cid.as_str().to_string(),
        serial: serial.trim().to_string(),
        bytes: image.len(),
    })
}

fn refuse_system_disk(dest: &Path) -> Result<(), OpError> {
    let raw = dest.to_string_lossy().to_ascii_lowercase();
    let forbidden = [
        "/",
        "/boot",
        "/dev/sda",
        "/dev/nvme0n1",
        "c:\\windows",
        "c:\\",
        "\\\\.\\physicaldrive0",
    ];
    if forbidden.iter().any(|p| raw == *p || raw.starts_with(&format!("{p}\\")) || raw.starts_with(&format!("{p}/")))
        && dest.components().count() <= 2
    {
        return Err(OpError::Forbidden(format!(
            "refusing to flash system path {}",
            dest.display()
        )));
    }
    Ok(())
}

pub fn write_bundle_sidecar(dir: &Path, packed: &PackedBundle, payload: &[u8]) -> Result<PathBuf, OpError> {
    std::fs::create_dir_all(dir).map_err(|e| OpError::External(e.to_string()))?;
    let bin = dir.join("bundle.bin");
    std::fs::write(&bin, payload).map_err(|e| OpError::External(e.to_string()))?;
    let meta = dir.join("bundle.json");
    std::fs::write(&meta, serde_json::to_vec_pretty(packed).map_err(|e| OpError::External(e.to_string()))?)
        .map_err(|e| OpError::External(e.to_string()))?;
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hardware_deployer_identity::{sign_in_with_mata, GrantBook};

    fn factory_caller() -> Caller {
        let signed = sign_in_with_mata("factory-node", Some("factory-seed")).unwrap();
        let mut grants = GrantBook::new();
        grants.grant_factory(signed.session.did.as_str());
        grants.caller(signed.session.did.as_str())
    }

    #[test]
    fn pack_is_content_addressed() {
        let caller = factory_caller();
        let a = pack_bundle(&caller, "did:mata:acme", "nas", b"abc").unwrap();
        let b = pack_bundle(&caller, "did:mata:acme", "nas", b"abc").unwrap();
        assert_eq!(a.cid, b.cid);
        let c = pack_bundle(&caller, "did:mata:acme", "nas", b"abd").unwrap();
        assert_ne!(a.cid, c.cid);
    }

    #[test]
    fn flash_writes_a_file_not_a_system_disk() {
        let caller = factory_caller();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("disk.img");
        let receipt = flash_image(&caller, b"image-bytes", &dest, "SN-2").unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"image-bytes");
        assert_eq!(receipt.serial, "SN-2");
        assert!(flash_image(&caller, b"x", Path::new("/"), "SN").is_err());
    }
}
