//! Warteliste mit Double-Opt-in: Eintrag, Bestätigung, Abmeldung. Eine Datei `_admin/waitlist.json`, geändert nur unter
//! der Dateisperre aus `admin` (Server und Befehlszeile dürfen gleichzeitig arbeiten).

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::admin::{locked, other, write_atomic};
use crate::auth::{random_bytes, random_hex};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub email: String,
    pub at: u64,
    #[serde(default)]
    pub confirmed_at: Option<u64>,
    /// Wann zuletzt eine Bestätigungsmail rausging (Wartezeit gegen Mail-Fluten)
    #[serde(default)]
    pub mail_at: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Joined {
    New { id: String },
    Existing { id: String, confirmed: bool, last_mail: Option<u64> },
    Full,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Confirmed {
    Now,
    Already,
    Unknown,
}

#[derive(Deserialize)]
struct LegacyLine {
    email: String,
    at: u64,
}

fn read(dir: &Path) -> io::Result<Vec<Entry>> {
    match fs::read_to_string(dir.join("waitlist.json")) {
        Ok(text) => return serde_json::from_str(&text).map_err(other),
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        Err(_) => {}
    }
    // Ältere Fassung: eine JSON-Zeile je Adresse, ohne ID und Bestätigung
    match fs::read_to_string(dir.join("waitlist.jsonl")) {
        Ok(text) => text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let line: LegacyLine = serde_json::from_str(l).map_err(other)?;
                Ok(Entry { id: random_hex(8)?, email: line.email, at: line.at, confirmed_at: None, mail_at: None })
            })
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn write(dir: &Path, entries: &[Entry]) -> io::Result<()> {
    write_atomic(&dir.join("waitlist.json"), &serde_json::to_vec_pretty(entries).map_err(other)?)
}

/// Trägt eine (geprüfte, normalisierte) Adresse ein oder meldet den bestehenden Eintrag.
pub fn waitlist_add(data: &Path, email: &str, now: u64, max: usize) -> io::Result<Joined> {
    locked(data, |dir| {
        let mut entries = read(dir)?;
        if let Some(e) = entries.iter().find(|e| e.email == email) {
            return Ok(Joined::Existing { id: e.id.clone(), confirmed: e.confirmed_at.is_some(), last_mail: e.mail_at });
        }
        if entries.len() >= max {
            return Ok(Joined::Full);
        }
        let id = random_hex(8)?;
        entries.push(Entry { id: id.clone(), email: email.to_string(), at: now, confirmed_at: None, mail_at: None });
        write(dir, &entries)?;
        Ok(Joined::New { id })
    })
}

pub fn mark_mailed(data: &Path, id: &str, now: u64) -> io::Result<()> {
    locked(data, |dir| {
        let mut entries = read(dir)?;
        if let Some(e) = entries.iter_mut().find(|e| e.id == id) {
            e.mail_at = Some(now);
            write(dir, &entries)?;
        }
        Ok(())
    })
}

/// Nur für Tests und Wartung: vergisst den Zeitpunkt der letzten Mail einer Adresse.
pub fn forget_last_mail(data: &Path, email: &str) -> io::Result<()> {
    locked(data, |dir| {
        let mut entries = read(dir)?;
        entries.iter_mut().filter(|e| e.email == email).for_each(|e| e.mail_at = None);
        write(dir, &entries)
    })
}

pub fn confirm(data: &Path, id: &str, now: u64) -> io::Result<Confirmed> {
    locked(data, |dir| {
        let mut entries = read(dir)?;
        let Some(entry) = entries.iter_mut().find(|e| e.id == id) else { return Ok(Confirmed::Unknown) };
        if entry.confirmed_at.is_some() {
            return Ok(Confirmed::Already);
        }
        entry.confirmed_at = Some(now);
        write(dir, &entries)?;
        Ok(Confirmed::Now)
    })
}

/// Löscht den Eintrag; `true`, wenn es ihn gab.
pub fn remove(data: &Path, id: &str) -> io::Result<bool> {
    locked(data, |dir| {
        let mut entries = read(dir)?;
        let before = entries.len();
        entries.retain(|e| e.id != id);
        if entries.len() == before {
            return Ok(false);
        }
        write(dir, &entries)?;
        Ok(true)
    })
}

/// Löscht Adressen, die seit mehr als `max_age` Sekunden unbestätigt sind; liefert die Zahl der gelöschten.
pub fn prune_unconfirmed(data: &Path, now: u64, max_age: u64) -> io::Result<usize> {
    locked(data, |dir| {
        let mut entries = read(dir)?;
        let before = entries.len();
        entries.retain(|e| e.confirmed_at.is_some() || now.saturating_sub(e.at) <= max_age);
        let removed = before - entries.len();
        if removed > 0 {
            write(dir, &entries)?;
        }
        Ok(removed)
    })
}

/// Alle Adressen in der Reihenfolge der Eintragung (bestätigte und offene).
pub fn waitlist_emails(data: &Path) -> io::Result<Vec<String>> {
    locked(data, |dir| Ok(read(dir)?.into_iter().map(|e| e.email).collect()))
}

pub fn waitlist_entries(data: &Path) -> io::Result<Vec<Entry>> {
    locked(data, read)
}

/// Geheimer Schlüssel für signierte Links; wird beim ersten Gebrauch erzeugt (Datei nur für den Besitzer lesbar).
pub fn secret(data: &Path) -> io::Result<Vec<u8>> {
    locked(data, |dir| {
        let path = dir.join("secret.key");
        if let Ok(text) = fs::read_to_string(&path) {
            let bytes: Vec<u8> = (0..text.trim().len() / 2).filter_map(|i| u8::from_str_radix(&text.trim()[2 * i..2 * i + 2], 16).ok()).collect();
            if bytes.len() == 32 {
                return Ok(bytes);
            }
        }
        let bytes = random_bytes(32)?;
        write_atomic(&path, bytes.iter().map(|b| format!("{b:02x}")).collect::<String>().as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        }
        Ok(bytes)
    })
}
