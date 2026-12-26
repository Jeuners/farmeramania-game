//! TLS für alle Verbindungen des Spiels: rustls mit dem Anbieter aws-lc-rs und post-quanten-hybridem Schlüsselaustausch
//! zuerst (X25519MLKEM768 = X25519 + ML-KEM-768, FIPS 203). Kann der Gegenüber das nicht, fällt die Verbindung auf X25519
//! zurück; ob PQ ausgehandelt wurde, zeigt bei Cloudflare `/cdn-cgi/trace` (`kex=`).

use std::sync::Arc;

use rustls::crypto::aws_lc_rs::{default_provider, kx_group};
use rustls::crypto::CryptoProvider;

/// Der Anbieter mit fester Reihenfolge der Schlüsselaustausch-Gruppen: Post-Quanten-Hybrid zuerst.
pub fn provider() -> CryptoProvider {
    let mut provider = default_provider();
    provider.kx_groups = vec![kx_group::X25519MLKEM768, kx_group::X25519, kx_group::SECP256R1, kx_group::SECP384R1];
    provider
}

/// Setzt den Anbieter prozessweit (für alle ureq-Agenten, auch Radio und Figuren-KI). Mehrfacher Aufruf schadet nicht.
pub fn install() {
    let _ = provider().install_default();
}

/// TLS-Einstellung für ureq mit diesem Anbieter.
pub fn ureq_tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::Rustls).unversioned_rustls_crypto_provider(Arc::new(provider())).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn post_quantum_hybrid_comes_first() {
        let p = provider();
        assert_eq!(p.kx_groups[0].name(), rustls::NamedGroup::X25519MLKEM768);
        assert!(p.kx_groups.iter().any(|g| g.name() == rustls::NamedGroup::X25519), "Rückfall auf X25519 bleibt möglich");
    }
}
