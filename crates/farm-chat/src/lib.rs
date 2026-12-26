//! Dorfplatz: Gruppenchat aller Spieler, Ende-zu-Ende verschlüsselt mit MLS (RFC 9420).
//!
//! Jedes Gerät ist ein eigenes Mitglied der Gruppe und hat eigene Schlüssel. Suite:
//! `MLS_128_MLKEM768X25519_CHACHA20POLY1305_SHA384_MLDSA44` – Schlüsselaustausch hybrid (X25519 + ML-KEM-768),
//! Inhalt ChaCha20-Poly1305, Signaturen ML-DSA-44. Der Server ([`farm_session::village`]) sieht nur Geheimtext.
//!
//! [`Chat`] ist der Stand eines Geräts; [`Chat::tick`] erledigt einen Abgleich mit dem Server (abrufen, entschlüsseln,
//! aufnehmen, senden). Der Client ruft ihn in einem eigenen Thread alle paar Sekunden auf.

mod engine;
#[cfg(feature = "keychain")]
pub mod keychain;
mod payload;
mod provider;
pub mod safety;
pub mod seal;
pub mod transport;

pub use engine::{Chat, ChatError, Line, LineKind, MemberInfo, Phase, Tick, CIPHERSUITE};
pub use transport::{HttpTransport, NetError, Transport};

/// Kryptografisch sicherer Zufall des Betriebssystems (für Schlüssel und Nonces außerhalb von MLS).
pub fn random<const N: usize>() -> [u8; N] {
    provider::Provider::default().random::<N>()
}
