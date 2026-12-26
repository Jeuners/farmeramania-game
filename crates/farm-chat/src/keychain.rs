//! Schlüssel für die Chat-Datei im Schlüsselbund des Betriebssystems (macOS Keychain, Windows Anmeldeinformationen).
//! Ohne Schlüsselbund kein Chat: Die Datei bleibt dann unlesbar, der Hof ist davon nicht betroffen.

use farm_session::village::{b64, unb64};

const SERVICE: &str = "de.farmeramania.dorfplatz";

/// Liest den Schlüssel für `account` oder legt einen neuen an (`fresh` liefert 32 Zufallsbytes).
pub fn key(account: &str, fresh: impl FnOnce() -> [u8; 32]) -> Result<[u8; 32], String> {
    let entry = keyring::Entry::new(SERVICE, account).map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(text) => unb64(&text).and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok()).ok_or_else(|| "Schlüssel im Schlüsselbund beschädigt".to_string()),
        Err(keyring::Error::NoEntry) => {
            let key = fresh();
            entry.set_password(&b64(&key)).map_err(|e| e.to_string())?;
            Ok(key)
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Schlüssel entfernen (z. B. nach dem Abmelden vom Server).
pub fn forget(account: &str) -> Result<(), String> {
    match keyring::Entry::new(SERVICE, account).and_then(|e| e.delete_credential()) {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
