//! Datei-Verschlüsselung für den Chat-Stand auf der Platte (Schlüssel aus dem Schlüsselbund des Systems).
//! Format: `FMC1` · 12 Byte Nonce · ChaCha20-Poly1305-Geheimtext.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

const MAGIC: &[u8; 4] = b"FMC1";

pub fn seal(key: &[u8; 32], nonce: [u8; 12], plaintext: &[u8]) -> Vec<u8> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&nonce);
    // Verschlüsseln schlägt nur bei absurd großen Daten fehl
    out.extend(cipher.encrypt(Nonce::from_slice(&nonce), plaintext).unwrap_or_default());
    out
}

/// `None`, wenn der Schlüssel nicht passt oder die Datei verändert wurde.
pub fn open(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    let rest = sealed.strip_prefix(MAGIC)?;
    if rest.len() < 12 {
        return None;
    }
    let (nonce, ciphertext) = rest.split_at(12);
    ChaCha20Poly1305::new(Key::from_slice(key)).decrypt(Nonce::from_slice(nonce), ciphertext).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_data_opens_only_with_the_right_key_and_unchanged() {
        let key = [7u8; 32];
        let sealed = seal(&key, [1; 12], b"Hof-Geheimnis");
        assert_eq!(open(&key, &sealed).unwrap(), b"Hof-Geheimnis");
        assert!(open(&[8u8; 32], &sealed).is_none());
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(open(&key, &tampered).is_none());
        assert!(!sealed.windows(4).any(|w| w == b"Geh"), "kein Klartext in der Datei");
    }
}
