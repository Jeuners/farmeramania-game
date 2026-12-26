//! Die signierte Versionsdatei: `{"payload": "<JSON als Text>", "signature": "<hex>"}`. Signiert ist genau der Text in `payload`.

use std::collections::BTreeMap;
use std::fmt;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const DAMAGED: &str = "Die Update-Angaben sind nicht echt oder beschädigt. Es wurde nichts installiert.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|p| if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) { None } else { p.parse().ok() });
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Eine Programmdatei neben `update.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

impl Program {
    pub fn describe(name: &str, bytes: &[u8]) -> Self {
        Self { name: name.to_string(), size: bytes.len() as u64, sha256: hex(&Sha256::digest(bytes)) }
    }

    pub fn matches(&self, bytes: &[u8]) -> Result<(), String> {
        if Self::describe(&self.name, bytes) == *self {
            return Ok(());
        }
        Err("Die geladene Datei stimmt nicht mit den Angaben überein. Es wurde nichts installiert.".into())
    }

    /// Nur ein einfacher Dateiname, kein Pfad und keine fremde Adresse.
    fn has_plain_name(&self) -> bool {
        !self.name.is_empty() && !self.name.starts_with('.') && self.name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Payload {
    version: String,
    #[serde(default)]
    notes: String,
    programs: BTreeMap<String, Program>,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: Version,
    pub notes: String,
    pub programs: BTreeMap<String, Program>,
}

impl Manifest {
    /// Prüft zuerst die Signatur und liest erst danach den Inhalt.
    pub fn verify(raw: &[u8], public_key: &str) -> Result<Self, String> {
        let envelope: Envelope = serde_json::from_slice(raw).map_err(|_| DAMAGED)?;
        let key: [u8; 32] = unhex(public_key).and_then(|k| k.try_into().ok()).ok_or(DAMAGED)?;
        let signature: [u8; 64] = unhex(&envelope.signature).and_then(|s| s.try_into().ok()).ok_or(DAMAGED)?;
        VerifyingKey::from_bytes(&key).and_then(|k| k.verify_strict(envelope.payload.as_bytes(), &Signature::from_bytes(&signature))).map_err(|_| DAMAGED)?;
        let payload: Payload = serde_json::from_str(&envelope.payload).map_err(|_| DAMAGED)?;
        let version = Version::parse(&payload.version).ok_or(DAMAGED)?;
        if !payload.programs.values().all(Program::has_plain_name) {
            return Err(DAMAGED.into());
        }
        Ok(Self { version, notes: payload.notes, programs: payload.programs })
    }

    /// Erzeugt den Inhalt von `update.json` (nur beim Veröffentlichen gebraucht).
    pub fn sign(&self, seed: &[u8; 32]) -> String {
        let payload = Payload { version: self.version.to_string(), notes: self.notes.clone(), programs: self.programs.clone() };
        let payload = serde_json::to_string(&payload).expect("Text und Zahlen lassen sich immer schreiben");
        let signature = hex(&SigningKey::from_bytes(seed).sign(payload.as_bytes()).to_bytes());
        serde_json::to_string(&Envelope { payload, signature }).expect("Text lässt sich immer schreiben")
    }

    pub fn newer_than(&self, current: Version, system: &str) -> Result<Option<Program>, String> {
        if self.version <= current {
            return Ok(None);
        }
        self.programs.get(system).cloned().map(Some).ok_or_else(|| "Für dein System gibt es noch keine neue Fassung.".into())
    }
}

pub fn public_key_of(seed: &[u8; 32]) -> String {
    hex(SigningKey::from_bytes(seed).verifying_key().as_bytes())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7; 32];

    fn manifest(version: Version, name: &str) -> Manifest {
        Manifest { version, notes: "Neu: „Test“".into(), programs: BTreeMap::from([("windows".to_string(), Program::describe(name, b"programm"))]) }
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(Version::parse("0.10.0") > Version::parse("0.9.9"));
        assert_eq!(Version::parse("1.2.3"), Some(Version(1, 2, 3)));
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "+1.2.3", "1..3", "1.2.99999999999"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_signed_manifest_roundtrips() {
        let m = manifest(Version(0, 6, 0), "Farmeramania.exe");
        assert_eq!(Manifest::verify(m.sign(&SEED).as_bytes(), &public_key_of(&SEED)), Ok(m));
    }

    #[test]
    fn changed_content_foreign_keys_and_garbage_are_refused() {
        let signed = manifest(Version(0, 6, 0), "Farmeramania.exe").sign(&SEED);
        let key = public_key_of(&SEED);
        assert!(Manifest::verify(signed.replace("0.6.0", "0.7.0").as_bytes(), &key).is_err());
        assert!(Manifest::verify(signed.as_bytes(), &public_key_of(&[8; 32])).is_err());
        assert!(Manifest::verify(b"<html>", &key).is_err());
        assert!(Manifest::verify(br#"{"payload":"{}","signature":""}"#, &key).is_err());
    }

    #[test]
    fn file_names_cannot_leave_the_download_folder() {
        for name in ["../x.exe", "https://boese.example/x.exe", "a/b", "a\\b", "", ".versteckt"] {
            let signed = manifest(Version(0, 6, 0), name).sign(&SEED);
            assert!(Manifest::verify(signed.as_bytes(), &public_key_of(&SEED)).is_err(), "{name}");
        }
    }

    #[test]
    fn only_newer_versions_for_the_own_system_are_offered() {
        let m = manifest(Version(0, 6, 0), "Farmeramania.exe");
        assert!(m.newer_than(Version(0, 5, 9), "windows").unwrap().is_some());
        assert_eq!(m.newer_than(Version(0, 6, 0), "windows"), Ok(None));
        assert_eq!(m.newer_than(Version(1, 0, 0), "windows"), Ok(None));
        assert!(m.newer_than(Version(0, 5, 0), "macos").is_err());
    }

    #[test]
    fn a_program_must_match_size_and_checksum() {
        let p = Program::describe("a", b"programm");
        assert!(p.matches(b"programm").is_ok());
        assert!(p.matches(b"programn").is_err());
        assert!(p.matches(b"").is_err());
    }

    #[test]
    fn the_built_in_key_is_a_valid_key() {
        let key: [u8; 32] = unhex(crate::PUBLIC_KEY).unwrap().try_into().unwrap();
        assert!(VerifyingKey::from_bytes(&key).is_ok_and(|k| !k.is_weak()));
    }
}
