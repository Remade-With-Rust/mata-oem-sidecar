//! Persistence seam: **spacedb-store is the engine**. Per-entry rows only.

#![forbid(unsafe_code)]

use std::sync::Arc;

use argon2::{Algorithm, Argon2, Params, Version};
use hardware_deployer_core::{BundleCid, CapabilityClass, PairState, ProvenanceTier};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use spacedb_store::Durability;
use zeroize::Zeroizing;

#[cfg(not(target_arch = "wasm32"))]
pub use spacedb_store::RedbEngine;
pub use spacedb_store::{
    Collection, KeyProvider, KvEngine, MemEngine, StaticKeyProvider, StoreError, WriteTx, KEY_LEN,
};

const SCHEMA: u32 = 1;
const C_MAKER: &str = "makers";
const IX_MAKER: &str = "idx_makers";
const C_UNIT: &str = "units";
const IX_UNIT: &str = "idx_units";
const C_ANCHOR: &str = "anchors";
const IX_ANCHOR: &str = "idx_anchors";
const C_GRANT: &str = "grants";
const IX_GRANT: &str = "idx_grant";
const C_PROFILE: &str = "profiles";
const IX_PROFILE: &str = "idx_profiles";
const C_BOX: &str = "box";

pub fn derive_vault_key(passphrase: &[u8], salt: &[u8; 16]) -> Result<[u8; KEY_LEN], StoreError> {
    let params = Params::new(19 * 1024, 2, 1, Some(KEY_LEN))
        .map_err(|e| StoreError::Crypto(format!("argon2 params: {e}")))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    argon
        .hash_password_into(passphrase, salt, &mut out)
        .map_err(|e| StoreError::Crypto(format!("argon2: {e}")))?;
    Ok(out)
}

pub fn random_salt() -> Result<[u8; 16], StoreError> {
    let mut buf = [0u8; 16];
    getrandom::getrandom(&mut buf).map_err(|_| StoreError::Crypto("rng".into()))?;
    Ok(buf)
}

pub fn provider_from_passphrase(
    passphrase: &[u8],
    salt: &[u8; 16],
) -> Result<Arc<dyn KeyProvider>, StoreError> {
    let key = Zeroizing::new(derive_vault_key(passphrase, salt)?);
    Ok(Arc::new(StaticKeyProvider::new(*key)))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MakerRecord {
    pub did: String,
    pub model: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnitRecord {
    pub serial: String,
    pub maker_did: String,
    pub model: String,
    pub bundle_cid: String,
    pub profile_cid: String,
    pub statement: String,
    pub ek_hash: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnchorRecord {
    pub did: String,
    pub genesis_roster_hash_hex: String,
    pub roster_version: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CertifiedProfile {
    pub maker_did: String,
    pub model: String,
    pub allowed_ek_hashes: Vec<String>,
}

/// Stable per-box identity for mDNS `box_device_id` and the iroh secret.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalBoxRecord {
    pub device_id: String,
    pub iroh_secret_hex: String,
    pub pair: PairState,
}

pub fn generate_box_device_id() -> Result<String, StoreError> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).map_err(|_| StoreError::Crypto("rng".into()))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14],
        b[15]
    ))
}

pub fn generate_iroh_secret_hex() -> Result<String, StoreError> {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).map_err(|_| StoreError::Crypto("rng".into()))?;
    Ok(hex::encode(b))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EdgeStatus {
    pub pair: PairState,
    pub provenance: ProvenanceTier,
    pub capability: CapabilityClass,
    pub maker_did: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub bundle_cid: Option<BundleCid>,
}

pub struct EdgeDb<E: KvEngine> {
    engine: E,
    provider: Arc<dyn KeyProvider>,
}

impl<E: KvEngine> EdgeDb<E> {
    pub fn new(engine: E, provider: Arc<dyn KeyProvider>) -> Self {
        Self { engine, provider }
    }

    fn collection<V: Serialize + DeserializeOwned>(
        &self,
        name: &str,
    ) -> Result<Collection<String, V>, StoreError> {
        Collection::open_or_create(&self.engine, Arc::clone(&self.provider), name, SCHEMA)
    }

    pub fn put<V: Serialize + DeserializeOwned>(
        &self,
        collection: &str,
        id: &str,
        value: &V,
    ) -> Result<(), StoreError> {
        let col = self.collection::<V>(collection)?;
        let mut w = self.engine.begin_write(Durability::Immediate)?;
        col.put(&mut w, &id.to_string(), value)?;
        w.commit()?;
        Ok(())
    }

    pub fn get<V: Serialize + DeserializeOwned>(
        &self,
        collection: &str,
        id: &str,
    ) -> Result<Option<V>, StoreError> {
        let col = match Collection::<String, V>::open(
            &self.engine,
            Arc::clone(&self.provider),
            collection,
            SCHEMA,
        ) {
            Ok(c) => c,
            Err(StoreError::CollectionNotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let r = self.engine.begin_read()?;
        col.get(&r, &id.to_string())
    }

    fn index_push(&self, index: &str, id: &str) -> Result<(), StoreError> {
        let mut ids = self.get::<Vec<String>>(index, "ids")?.unwrap_or_default();
        if !ids.iter().any(|x| x == id) {
            ids.push(id.to_string());
            self.put(index, "ids", &ids)?;
        }
        Ok(())
    }

    pub fn persist_maker(&self, rec: &MakerRecord) -> Result<(), StoreError> {
        self.put(C_MAKER, &rec.did, rec)?;
        self.index_push(IX_MAKER, &rec.did)
    }

    pub fn load_maker(&self, did: &str) -> Result<Option<MakerRecord>, StoreError> {
        self.get(C_MAKER, did)
    }

    pub fn persist_unit(&self, rec: &UnitRecord) -> Result<(), StoreError> {
        self.put(C_UNIT, &rec.serial, rec)?;
        self.index_push(IX_UNIT, &rec.serial)
    }

    pub fn load_unit(&self, serial: &str) -> Result<Option<UnitRecord>, StoreError> {
        self.get(C_UNIT, serial)
    }

    pub fn list_unit_serials(&self) -> Result<Vec<String>, StoreError> {
        Ok(self.get::<Vec<String>>(IX_UNIT, "ids")?.unwrap_or_default())
    }

    pub fn persist_anchor(&self, rec: &AnchorRecord) -> Result<(), StoreError> {
        self.put(C_ANCHOR, &rec.did, rec)?;
        self.index_push(IX_ANCHOR, &rec.did)
    }

    pub fn load_anchor(&self, did: &str) -> Result<Option<AnchorRecord>, StoreError> {
        self.get(C_ANCHOR, did)
    }

    pub fn persist_did_grants(&self, did: &str, caps: &[String]) -> Result<(), StoreError> {
        self.put(C_GRANT, did, &caps.to_vec())?;
        self.index_push(IX_GRANT, did)
    }

    pub fn load_did_grants(&self, did: &str) -> Result<Vec<String>, StoreError> {
        Ok(self.get::<Vec<String>>(C_GRANT, did)?.unwrap_or_default())
    }

    pub fn list_grant_dids(&self) -> Result<Vec<String>, StoreError> {
        Ok(self.get::<Vec<String>>(IX_GRANT, "ids")?.unwrap_or_default())
    }

    pub fn persist_profile(&self, cid: &str, profile: &CertifiedProfile) -> Result<(), StoreError> {
        self.put(C_PROFILE, cid, profile)?;
        self.index_push(IX_PROFILE, cid)
    }

    pub fn load_profile(&self, cid: &str) -> Result<Option<CertifiedProfile>, StoreError> {
        self.get(C_PROFILE, cid)
    }

    pub fn persist_local_box(&self, rec: &LocalBoxRecord) -> Result<(), StoreError> {
        self.put(C_BOX, "self", rec)
    }

    pub fn load_local_box(&self) -> Result<Option<LocalBoxRecord>, StoreError> {
        self.get(C_BOX, "self")
    }
}

pub fn vault_passphrase_from_env() -> Result<Vec<u8>, StoreError> {
    match std::env::var("MATA_OEM_SIDECAR_VAULT") {
        Ok(s) if !s.is_empty() => Ok(s.into_bytes()),
        _ => Err(StoreError::Crypto(
            "MATA_OEM_SIDECAR_VAULT is required; refusing a default passphrase".into(),
        )),
    }
}

pub fn open_ephemeral_mem() -> Result<EdgeDb<MemEngine>, StoreError> {
    let mut pass = [0u8; 32];
    getrandom::getrandom(&mut pass).map_err(|_| StoreError::Crypto("rng".into()))?;
    EdgeDb::open_mem(&pass, &random_salt()?)
}

pub enum EdgeVault {
    Mem(EdgeDb<MemEngine>),
    #[cfg(not(target_arch = "wasm32"))]
    Disk(EdgeDb<RedbEngine>),
}

impl EdgeVault {
    pub fn ephemeral() -> Result<Self, StoreError> {
        Ok(Self::Mem(open_ephemeral_mem()?))
    }

    pub fn from_env() -> Result<Self, StoreError> {
        match std::env::var("MATA_OEM_SIDECAR_DATA_DIR") {
            Ok(dir) if !dir.is_empty() => {
                let pass = vault_passphrase_from_env()?;
                Self::open_dir(std::path::Path::new(&dir), &pass)
            }
            _ => Self::ephemeral(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_dir(dir: &std::path::Path, passphrase: &[u8]) -> Result<Self, StoreError> {
        std::fs::create_dir_all(dir).map_err(|e| StoreError::Engine(e.to_string()))?;
        let salt_path = dir.join("vault.salt");
        let salt = if salt_path.exists() {
            let bytes = std::fs::read(&salt_path).map_err(|e| StoreError::Engine(e.to_string()))?;
            if bytes.len() != 16 {
                return Err(StoreError::Crypto(format!(
                    "vault.salt must be 16 bytes, got {}",
                    bytes.len()
                )));
            }
            let mut salt = [0u8; 16];
            salt.copy_from_slice(&bytes);
            salt
        } else {
            let salt = random_salt()?;
            std::fs::write(&salt_path, salt).map_err(|e| StoreError::Engine(e.to_string()))?;
            salt
        };
        Ok(Self::Disk(EdgeDb::open_redb(
            dir.join("edge.redb"),
            passphrase,
            &salt,
        )?))
    }

    pub fn persist_maker(&self, rec: &MakerRecord) -> Result<(), StoreError> {
        match self {
            Self::Mem(db) => db.persist_maker(rec),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.persist_maker(rec),
        }
    }

    pub fn load_maker(&self, did: &str) -> Result<Option<MakerRecord>, StoreError> {
        match self {
            Self::Mem(db) => db.load_maker(did),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.load_maker(did),
        }
    }

    pub fn persist_unit(&self, rec: &UnitRecord) -> Result<(), StoreError> {
        match self {
            Self::Mem(db) => db.persist_unit(rec),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.persist_unit(rec),
        }
    }

    pub fn load_unit(&self, serial: &str) -> Result<Option<UnitRecord>, StoreError> {
        match self {
            Self::Mem(db) => db.load_unit(serial),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.load_unit(serial),
        }
    }

    pub fn persist_anchor(&self, rec: &AnchorRecord) -> Result<(), StoreError> {
        match self {
            Self::Mem(db) => db.persist_anchor(rec),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.persist_anchor(rec),
        }
    }

    pub fn persist_did_grants(&self, did: &str, caps: &[String]) -> Result<(), StoreError> {
        match self {
            Self::Mem(db) => db.persist_did_grants(did, caps),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.persist_did_grants(did, caps),
        }
    }

    pub fn load_did_grants(&self, did: &str) -> Result<Vec<String>, StoreError> {
        match self {
            Self::Mem(db) => db.load_did_grants(did),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.load_did_grants(did),
        }
    }

    pub fn list_grant_dids(&self) -> Result<Vec<String>, StoreError> {
        match self {
            Self::Mem(db) => db.list_grant_dids(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.list_grant_dids(),
        }
    }

    pub fn persist_profile(&self, cid: &str, profile: &CertifiedProfile) -> Result<(), StoreError> {
        match self {
            Self::Mem(db) => db.persist_profile(cid, profile),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.persist_profile(cid, profile),
        }
    }

    pub fn load_profile(&self, cid: &str) -> Result<Option<CertifiedProfile>, StoreError> {
        match self {
            Self::Mem(db) => db.load_profile(cid),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.load_profile(cid),
        }
    }

    pub fn persist_local_box(&self, rec: &LocalBoxRecord) -> Result<(), StoreError> {
        match self {
            Self::Mem(db) => db.persist_local_box(rec),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.persist_local_box(rec),
        }
    }

    pub fn load_local_box(&self) -> Result<Option<LocalBoxRecord>, StoreError> {
        match self {
            Self::Mem(db) => db.load_local_box(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Disk(db) => db.load_local_box(),
        }
    }
}

impl EdgeDb<MemEngine> {
    pub fn open_mem(passphrase: &[u8], salt: &[u8; 16]) -> Result<Self, StoreError> {
        Ok(Self::new(
            MemEngine::new(),
            provider_from_passphrase(passphrase, salt)?,
        ))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl EdgeDb<RedbEngine> {
    pub fn open_redb(
        path: impl AsRef<std::path::Path>,
        passphrase: &[u8],
        salt: &[u8; 16],
    ) -> Result<Self, StoreError> {
        let engine = RedbEngine::open(path)?;
        Ok(Self::new(engine, provider_from_passphrase(passphrase, salt)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_entry_unit_round_trip() {
        let db = EdgeDb::open_mem(b"phase-2", &[7u8; 16]).expect("open");
        let rec = UnitRecord {
            serial: "SN-1".into(),
            maker_did: "did:mata:acme".into(),
            model: "nas-4bay".into(),
            bundle_cid: "aa".repeat(32),
            profile_cid: "bb".repeat(32),
            statement: "jws".into(),
            ek_hash: Some("ek".into()),
        };
        db.persist_unit(&rec).unwrap();
        assert_eq!(db.load_unit("SN-1").unwrap().as_ref(), Some(&rec));
        assert_eq!(db.list_unit_serials().unwrap(), vec!["SN-1".to_string()]);
    }

    #[test]
    fn local_box_round_trip() {
        let db = EdgeDb::open_mem(b"box", &[9u8; 16]).expect("open");
        let rec = LocalBoxRecord {
            device_id: generate_box_device_id().unwrap(),
            iroh_secret_hex: generate_iroh_secret_hex().unwrap(),
            pair: PairState::Ready,
        };
        db.persist_local_box(&rec).unwrap();
        assert_eq!(db.load_local_box().unwrap().as_ref(), Some(&rec));
        assert_eq!(rec.iroh_secret_hex.len(), 64);
    }

    #[test]
    fn ephemeral_vaults_do_not_share_a_key() {
        let a = open_ephemeral_mem().expect("a");
        let b = open_ephemeral_mem().expect("b");
        a.persist_did_grants("did:mata:a", &["edge:status".into()])
            .unwrap();
        assert!(b.load_did_grants("did:mata:a").unwrap().is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn independent_redb_connections_see_the_same_put() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("edge.redb");
        let pass = b"shared-vault";
        let salt = [3u8; 16];
        let a = EdgeDb::open_redb(&path, pass, &salt).unwrap();
        a.persist_maker(&MakerRecord {
            did: "did:mata:acme".into(),
            model: "nas-4bay".into(),
        })
        .unwrap();
        drop(a);
        let b = EdgeDb::open_redb(&path, pass, &salt).unwrap();
        let got = b.load_maker("did:mata:acme").unwrap().expect("row");
        assert_eq!(got.model, "nas-4bay");
    }
}
