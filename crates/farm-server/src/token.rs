//! Signierte Links: `t=<id>-<mac>` mit HMAC-SHA256 über Zweck und ID. Der Schlüssel liegt nur auf dem Server
//! (`_admin/secret.key`), die Links lassen sich daher jederzeit neu erzeugen, ohne sie zu speichern.

use sha2::{Digest, Sha256};

const BLOCK: usize = 64;
const MAC_HEX_CHARS: usize = 32;

pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Vergleich ohne frühen Abbruch.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Token für `purpose` (z. B. „confirm“) und Eintrag `id`.
pub fn make(secret: &[u8], purpose: &str, id: &str) -> String {
    let mac = hmac_sha256(secret, format!("{purpose}:{id}").as_bytes());
    format!("{id}-{}", &hex(&mac)[..MAC_HEX_CHARS])
}

/// Prüft das Token und liefert die ID, wenn Zweck und Signatur stimmen.
pub fn verify(secret: &[u8], purpose: &str, token: &str) -> Option<String> {
    let (id, _) = token.split_once('-')?;
    if id.is_empty() || id.len() > 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    same(&make(secret, purpose, id), token).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_the_rfc_4231_vectors() {
        assert_eq!(hex(&hmac_sha256(&[0x0b; 20], b"Hi There")), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
        assert_eq!(hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        // Schlüssel länger als ein Block (Testfall 6)
        assert_eq!(
            hex(&hmac_sha256(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn a_token_verifies_for_its_purpose_only() {
        let secret = b"geheim";
        let token = make(secret, "confirm", "abcd1234abcd1234");
        assert_eq!(verify(secret, "confirm", &token).as_deref(), Some("abcd1234abcd1234"));
        assert_eq!(verify(secret, "unsub", &token), None, "ein Bestätigungslink meldet nicht ab");
        assert_eq!(verify(b"anderer", "confirm", &token), None, "falscher Schlüssel");
    }

    #[test]
    fn tampered_or_malformed_tokens_are_rejected() {
        let secret = b"geheim";
        let token = make(secret, "confirm", "abcd1234abcd1234");
        let mut flipped = token.clone();
        flipped.replace_range(flipped.len() - 1.., if token.ends_with('0') { "1" } else { "0" });
        for bad in [flipped, token.replace("abcd1234abcd1234", "ffff1234abcd1234"), String::new(), "-".into(), "nur-ein-text".into(), "abcd".into(), format!("{token}0"), token[..token.len() - 1].to_string()] {
            assert_eq!(verify(secret, "confirm", &bad), None, "{bad:?}");
        }
    }

    #[test]
    fn tokens_are_stable_and_url_safe() {
        let token = make(b"k", "confirm", "0011223344556677");
        assert_eq!(token, make(b"k", "confirm", "0011223344556677"));
        assert!(token.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    }
}
