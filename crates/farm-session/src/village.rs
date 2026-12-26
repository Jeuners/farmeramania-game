//! Dorfplatz: Protokoll zwischen Client und Server für das Zusammenspiel online.
//!
//! Der Chat ist Ende-zu-Ende verschlüsselt (MLS, RFC 9420, Suite [`CHAT_SUITE`]). Der Server ist nur Briefträger
//! („Delivery Service“): Er nimmt verschlüsselte Nachrichten und Gruppenwechsel (Commits) entgegen, gibt ihnen eine feste
//! Reihenfolge und verteilt sie. Lesen kann er sie nicht. Alle Binärdaten reisen als Base64 (Standard-Alphabet).
//!
//! * `GET  /v1/village/sync?device=<id>&since=<nr>` → [`SyncResponse`] (auch „wer ist da“)
//! * `POST /v1/village/device`  [`DeviceRequest`]  → [`DeviceResponse`] (Gerät anmelden, Schlüsselpakete nachlegen)
//! * `POST /v1/village/found`   [`FoundRequest`]   → [`PostResponse`] (erstes Gerät gründet die Gruppe)
//! * `POST /v1/village/claim`   [`ClaimRequest`]   → [`ClaimResponse`] (Schlüsselpaket eines neuen Geräts abholen)
//! * `POST /v1/village/commit`  [`CommitRequest`]  → [`PostResponse`] (Gruppenwechsel, ggf. mit Willkommen)
//! * `POST /v1/village/message` [`MessageRequest`] → [`PostResponse`] (verschlüsselte Nachricht)
//! * `POST /v1/village/report`  [`ReportRequest`]  → [`PostResponse`] (Meldung an den Betreiber, freiwillig im Klartext)
//!
//! Alle Anfragen brauchen das Spieler-Token (`Authorization: Bearer`). Ein Gerät gehört immer zu genau einem Spieler.

use serde::{Deserialize, Serialize};

/// MLS-Suite des Dorfplatzes: Schlüsselaustausch hybrid X25519 + ML-KEM-768 (X-Wing), Inhalt ChaCha20-Poly1305,
/// Hash SHA-384, Signaturen ML-DSA-44 (FIPS 204). Damit sind Vertraulichkeit und Absender post-quanten-geschützt.
pub const CHAT_SUITE: &str = "MLS_128_MLKEM768X25519_CHACHA20POLY1305_SHA384_MLDSA44";

/// Nachrichten und Gruppenwechsel bleiben so lange auf dem Server (danach gelöscht).
pub const RETENTION_SECS: u64 = 7 * 86_400;
/// Höchstlänge einer Chat-Nachricht in Zeichen (prüft der Client vor dem Verschlüsseln).
pub const MESSAGE_MAX_CHARS: usize = 200;
/// „Gerade im Dorf“: zuletzt aktiv vor höchstens so vielen Sekunden.
pub const ONLINE_SECS: u64 = 300;
/// So viele Schlüsselpakete hält der Server je Gerät höchstens vor.
pub const KEY_PACKAGES_MAX: usize = 4;

/// Gerätekennung: 16 Hex-Zeichen, vom Gerät selbst gewürfelt.
pub fn valid_device_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// MLS-Identität eines Geräts in der Gruppe. Bindet Gerät und Spieler; jeder Client prüft sie beim Aufnehmen.
pub fn member_identity(player: &str, device: &str) -> String {
    format!("farmeramania:{player}:{device}")
}

/// Umkehrung von [`member_identity`]: (Spieler, Gerät).
pub fn parse_identity(identity: &[u8]) -> Option<(String, String)> {
    let text = std::str::from_utf8(identity).ok()?;
    let rest = text.strip_prefix("farmeramania:")?;
    let (player, device) = rest.split_once(':')?;
    (!player.is_empty() && valid_device_id(device)).then(|| (player.to_string(), device.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    /// Wartet auf Aufnahme in die Gruppe
    Pending,
    /// Mitglied der Gruppe
    Member,
    /// Hat seine Schlüssel verloren: altes Blatt wird entfernt, danach neu aufgenommen
    Rejoin,
    /// Vom Betreiber ausgeschlossen; wird aus der Gruppe entfernt
    Removing,
    /// Nicht mehr in der Gruppe
    Removed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRequest {
    pub device: String,
    /// Öffentlicher Signaturschlüssel des Geräts (ML-DSA-44, Base64); prüft Meldungen.
    pub signature_key: String,
    /// Neue Schlüsselpakete (MLS KeyPackage, Base64); der Server hält höchstens [`KEY_PACKAGES_MAX`].
    #[serde(default)]
    pub key_packages: Vec<String>,
    /// Schlüssel verloren oder Gruppe nicht mehr lesbar: neu aufnehmen lassen.
    #[serde(default)]
    pub reset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceResponse {
    pub status: DeviceStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoundRequest {
    pub device: String,
    /// Gruppen-ID (vom Gründer gewürfelt, Hex)
    pub group: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimRequest {
    pub device: String,
    /// Gerät, das aufgenommen werden soll
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimResponse {
    pub key_package: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitRequest {
    pub device: String,
    /// Epoche, auf der der Commit aufbaut; der Server nimmt nur Commits auf die aktuelle Epoche an.
    pub epoch: u64,
    pub commit: String,
    /// Willkommen für neu aufgenommene Geräte (eine Nachricht für alle)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub welcome: Option<String>,
    #[serde(default)]
    pub added: Vec<String>,
    #[serde(default)]
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageRequest {
    pub device: String,
    pub epoch: u64,
    /// Kennung des Absenders für die Nachricht; doppelt geschickte Nachrichten (Netzfehler) zählen einmal.
    pub cid: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostResponse {
    pub seq: u64,
}

/// Meldung einer Nachricht. Der Meldende gibt den Klartext freiwillig heraus; die Signatur des Absenders
/// (über Gruppe, Kennung und Text) belegt, dass der Text wirklich von diesem Gerät stammt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportRequest {
    pub device: String,
    pub seq: u64,
    pub sender_device: String,
    pub cid: String,
    pub text: String,
    pub signature: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// MLS-Commit (Gruppenwechsel)
    Commit,
    /// MLS-Anwendungsnachricht (Chat, verschlüsselt)
    Message,
    /// Dorf-Anzeige vom Server, Klartext ohne Texte der Spieler
    Notice,
    /// Betreiber hat Nachricht `target` gelöscht
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u64,
    /// Serverzeit beim Eingang
    pub at: u64,
    pub kind: EntryKind,
    /// Absender-Gerät und -Spieler (leer bei Server-Einträgen)
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub player: String,
    /// Epoche, in der die Nachricht verschlüsselt ist bzw. auf der der Commit aufbaut
    #[serde(default)]
    pub epoch: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cid: String,
    /// Klartext einer Dorf-Anzeige
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Bei `Delete`: die gelöschte Nachricht
    #[serde(default, skip_serializing_if = "is_zero")]
    pub target: u64,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// Nummer des Commits, mit dem das Gerät aufgenommen wurde; danach geht es weiter.
    pub after_seq: u64,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub player: String,
    pub name: String,
    /// Gerade im Dorf (aktiv in den letzten [`ONLINE_SECS`])
    pub online: bool,
    /// Geräte, die Mitglied der Gruppe sein sollen
    #[serde(default)]
    pub devices: Vec<String>,
}

/// Gerät, das auf Aufnahme wartet, mit seinem Spieler (muss zur Identität im Schlüsselpaket passen).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Joiner {
    pub device: String,
    pub player: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncResponse {
    pub server_time: u64,
    /// Spieler-ID des Anfragenden
    pub player: String,
    /// Chat beim Server eingeschaltet (`FARM_CHAT`); „wer ist da“ gibt es immer.
    pub chat: bool,
    /// Gruppen-ID, sobald ein Gerät die Gruppe gegründet hat
    #[serde(default)]
    pub group: Option<String>,
    pub epoch: u64,
    /// Stand dieses Geräts (`None`: noch nicht angemeldet)
    #[serde(default)]
    pub status: Option<DeviceStatus>,
    #[serde(default)]
    pub welcome: Option<Welcome>,
    /// Einträge nach `since` (höchstens eine Seite; `more` sagt, ob noch mehr kommt)
    pub entries: Vec<Entry>,
    pub more: bool,
    /// Kleinste noch vorhandene Nummer (ältere sind gelöscht)
    pub first_seq: u64,
    pub last_seq: u64,
    /// Dieses Gerät soll gerade Aufnahmen und Entfernungen erledigen (nur eins zur Zeit, sonst gäbe es Konflikte).
    pub duty: bool,
    /// Geräte mit Schlüsselpaket, die auf Aufnahme warten
    #[serde(default)]
    pub to_add: Vec<Joiner>,
    /// Geräte, deren Blatt aus der Gruppe entfernt werden soll (Ausschluss oder Neuaufnahme)
    #[serde(default)]
    pub to_remove: Vec<String>,
    pub people: Vec<Person>,
    /// Nur noch so viele Schlüsselpakete liegen für dieses Gerät bereit
    pub key_packages_left: usize,
    /// Dieser Spieler darf gerade nicht schreiben (bis Serverzeit)
    #[serde(default)]
    pub muted_until: Option<u64>,
}

/// Was der Absender zusätzlich zur MLS-Signatur unterschreibt, damit eine Meldung prüfbar ist:
/// Gruppe, Nachrichtenkennung und Text, mit Kennzeichen davor (Signatur gilt nur für diesen Zweck).
pub fn signed_text(group: &str, cid: &str, text: &str) -> Vec<u8> {
    let mut out = b"farmeramania-dorfplatz-v1\0".to_vec();
    for part in [group, cid, text] {
        out.extend_from_slice(part.as_bytes());
        out.push(0);
    }
    out
}

/// Base64 (Standard-Alphabet, mit Auffüllung).
pub fn b64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn unb64(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_roundtrip_and_reject_garbage() {
        let id = member_identity("a1b2", "0123456789abcdef");
        assert_eq!(parse_identity(id.as_bytes()), Some(("a1b2".into(), "0123456789abcdef".into())));
        assert_eq!(parse_identity(b"farmeramania:a1b2:kurz"), None);
        assert_eq!(parse_identity(b"anderes:a1b2:0123456789abcdef"), None);
        assert_eq!(parse_identity(&[0xff, 0xfe]), None);
    }

    #[test]
    fn device_ids_are_sixteen_lowercase_hex_digits() {
        assert!(valid_device_id("0123456789abcdef"));
        assert!(!valid_device_id("0123456789ABCDEF"));
        assert!(!valid_device_id("0123456789abcde"));
        assert!(!valid_device_id("../../etc/passwd"));
    }

    #[test]
    fn base64_roundtrips() {
        let bytes = [0u8, 1, 2, 250, 255];
        assert_eq!(unb64(&b64(&bytes)).unwrap(), bytes);
        assert!(unb64("%%%").is_none());
    }
}
