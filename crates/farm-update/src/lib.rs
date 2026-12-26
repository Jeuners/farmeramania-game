//! Updates für Farmeramania. Ohne Zustimmung des Spielers passiert hier nichts: der Client ruft `check` nur auf,
//! wenn der Schalter an ist, und `install` nur nach einem Klick.
//!
//! Vertrauen: `update.json` trägt eine Ed25519-Signatur, der öffentliche Schlüssel steckt im Programm. Die Versionsdatei
//! nennt Größe und SHA-256 jeder Programmdatei. Ein gekaperter Webserver kann damit kein fremdes Programm unterschieben.
//! Gleiche oder ältere Versionen werden nie angeboten.

pub mod install;
pub mod manifest;

use std::path::{Path, PathBuf};
use std::time::Duration;

pub use manifest::{Manifest, Version};

pub const BASE_URL: &str = "https://farmeramania.de/download/";
/// Öffentlicher Schlüssel (hex). Der private liegt nur im Schlüsselbund des Build-Rechners.
pub const PUBLIC_KEY: &str = "0921ab609749abca102bc3f7659dafa117b73c1ef7f24b5a9ddd68fcbcf8a467";
const MANIFEST_MAX: u64 = 64 * 1024;
const PROGRAM_MAX: u64 = 100 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: Version,
    pub notes: String,
    pub file: manifest::Program,
    base: String,
}

/// Woher die Updates kommen. `FARM_UPDATE_URL` ist nur für Tests auf dem eigenen Rechner erlaubt.
pub fn base_url() -> String {
    std::env::var("FARM_UPDATE_URL").ok().filter(|u| u.starts_with("http://127.0.0.1:") && u.ends_with('/')).unwrap_or_else(|| BASE_URL.to_string())
}

fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .user_agent(concat!("Farmeramania/", env!("CARGO_PKG_VERSION")))
        .tls_config(farm_session::tls::ureq_tls())
        .build()
        .into()
}

fn fetch(url: &str, secs: u64, limit: u64) -> Result<Vec<u8>, String> {
    let mut res = agent(secs).get(url).call().map_err(|e| {
        eprintln!("Update: {url}: {e}");
        "Der Update-Server ist gerade nicht erreichbar.".to_string()
    })?;
    res.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| {
        eprintln!("Update: {url}: {e}");
        "Der Download wurde unterbrochen.".to_string()
    })
}

/// Fragt nach einer neueren Version; `None` = diese ist aktuell.
pub fn check(base: &str, current: Version, system: &str) -> Result<Option<Update>, String> {
    let raw = fetch(&format!("{base}update.json"), 15, MANIFEST_MAX)?;
    let manifest = Manifest::verify(&raw, PUBLIC_KEY)?;
    manifest.newer_than(current, system).map(|found| found.map(|file| Update { version: manifest.version, notes: manifest.notes.clone(), file, base: base.to_string() }))
}

/// Lädt die Programmdatei und prüft Größe und Prüfsumme, bevor irgendetwas auf die Platte kommt.
pub fn download(update: &Update) -> Result<Vec<u8>, String> {
    let bytes = fetch(&format!("{}{}", update.base, update.file.name), 600, PROGRAM_MAX)?;
    update.file.matches(&bytes)?;
    Ok(bytes)
}

/// Lädt, tauscht aus und liefert den Pfad des neuen Programms. Die alte Version landet in `keep_dir`.
pub fn install(update: &Update, exe: &Path, keep_dir: &Path) -> Result<PathBuf, String> {
    let target = install::target_of(exe)?;
    install::writable(&target)?;
    let bytes = download(update)?;
    install::replace(&target, &bytes, keep_dir)
}
