//! MLS-Anbieter: Kryptografie aus RustCrypto (kann die Post-Quanten-Suiten) und ein Schlüsselspeicher im Speicher,
//! den wir selbst sichern (siehe `engine`).

use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

use farm_session::village::{b64, unb64};
use openmls_rust_crypto::{MemoryStorage, RustCrypto};
use openmls_traits::OpenMlsProvider;

#[derive(Default)]
pub struct Provider {
    crypto: RustCrypto,
    storage: MemoryStorage,
}

impl OpenMlsProvider for Provider {
    type CryptoProvider = RustCrypto;
    type RandProvider = RustCrypto;
    type StorageProvider = MemoryStorage;

    fn storage(&self) -> &MemoryStorage {
        &self.storage
    }

    fn crypto(&self) -> &RustCrypto {
        &self.crypto
    }

    fn rand(&self) -> &RustCrypto {
        &self.crypto
    }
}

impl Provider {
    /// Schlüsselspeicher als Base64-Tabelle (zum Sichern).
    pub fn export(&self) -> BTreeMap<String, String> {
        let values = self.storage.values.read().map(|v| v.clone()).unwrap_or_default();
        values.iter().map(|(k, v)| (b64(k), b64(v))).collect()
    }

    pub fn import(table: &BTreeMap<String, String>) -> Option<Self> {
        let mut values = HashMap::new();
        for (k, v) in table {
            values.insert(unb64(k)?, unb64(v)?);
        }
        Some(Self { crypto: RustCrypto::default(), storage: MemoryStorage { values: RwLock::new(values) } })
    }

    pub fn random<const N: usize>(&self) -> [u8; N] {
        use openmls_traits::random::OpenMlsRand;
        self.crypto.random_array::<N>().unwrap_or([0; N])
    }
}
