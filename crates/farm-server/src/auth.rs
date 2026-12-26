use axum::http::HeaderMap;
use sha2::{Digest, Sha256};

/// Hex-Zeichenkette aus `bytes` zufälligen Bytes des Betriebssystems.
pub fn random_hex(bytes: usize) -> std::io::Result<String> {
    Ok(hex(&random_bytes(bytes)?))
}

/// Zufällige Bytes des Betriebssystems.
pub fn random_bytes(count: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; count];
    getrandom::fill(&mut buf).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(buf)
}

/// SHA-256 des Tokens als Hex. Gespeichert wird nur der Hash, nie das Token selbst.
pub fn token_hash(token: &str) -> String {
    hex(Sha256::digest(token.as_bytes()).as_ref())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Das Token aus `Authorization: Bearer <token>`.
pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get("authorization")?.to_str().ok()?;
    value.strip_prefix("Bearer ").filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_tokens_differ_and_have_the_requested_length() {
        let (a, b) = (random_hex(16).unwrap(), random_hex(16).unwrap());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn hashing_is_stable_and_hides_the_token() {
        assert_eq!(token_hash("abc"), token_hash("abc"));
        assert_ne!(token_hash("abc"), token_hash("abd"));
        assert_eq!(token_hash("abc").len(), 64);
        assert!(!token_hash("abc").contains("abc"));
    }

    #[test]
    fn bearer_header_is_parsed() {
        let mut h = HeaderMap::new();
        assert_eq!(bearer(&h), None);
        h.insert("authorization", "Bearer geheim".parse().unwrap());
        assert_eq!(bearer(&h), Some("geheim"));
        h.insert("authorization", "Basic xyz".parse().unwrap());
        assert_eq!(bearer(&h), None);
    }
}
