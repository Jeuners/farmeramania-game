//! Updates im Spiel: standardmäßig aus. Erst wenn der Spieler den Schalter umlegt, fragt das Spiel beim Start nach einer
//! neuen Fassung; geladen und installiert wird nur nach einem Klick. Die Wahl steht in `update.json` im Datenordner.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use farm_update::{Update, Version};
use serde::{Deserialize, Serialize};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Prefs {
    #[serde(default)]
    enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    Checking,
    Current,
    Available(Update),
    Installing,
    /// Fertig ausgetauscht; der Pfad ist das neue Programm.
    Ready(PathBuf),
    Failed(String),
}

pub struct Updates {
    prefs_path: PathBuf,
    keep_dir: PathBuf,
    enabled: bool,
    state: Arc<Mutex<State>>,
}

fn load(path: &Path) -> Prefs {
    std::fs::read(path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

fn system() -> &'static str {
    std::env::consts::OS
}

impl Updates {
    /// Liest nur die Einstellung, ohne Netz.
    pub fn new(data_dir: &Path) -> Self {
        let prefs_path = data_dir.join("update.json");
        Self { enabled: load(&prefs_path).enabled, prefs_path, keep_dir: data_dir.join("vorherige-version"), state: Arc::new(Mutex::new(State::Idle)) }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn state(&self) -> State {
        self.state.lock().map_or(State::Idle, |s| s.clone())
    }

    /// Beim Programmstart: sucht nur, wenn der Spieler das eingeschaltet hat.
    pub fn on_start(&mut self) {
        if self.enabled {
            self.search();
        }
    }

    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        let saved = serde_json::to_vec(&Prefs { enabled: self.enabled }).map_err(|e| e.to_string()).and_then(|json| std::fs::write(&self.prefs_path, json).map_err(|e| e.to_string()));
        // Neuer Zustand: eine noch laufende Suche schreibt in den alten und bleibt damit folgenlos
        self.state = Arc::new(Mutex::new(State::Idle));
        if let Err(e) = saved {
            eprintln!("Update-Einstellung nicht gespeichert: {e}");
        }
        if self.enabled {
            self.search();
        }
    }

    pub fn search(&mut self) {
        if !self.enabled || matches!(self.state(), State::Checking | State::Installing | State::Ready(_)) {
            return;
        }
        self.run(State::Checking, || {
            let current = Version::parse(VERSION).ok_or("Unbekannte Programmversion")?;
            Ok(farm_update::check(&farm_update::base_url(), current, system())?.map_or(State::Current, State::Available))
        });
    }

    pub fn install(&mut self) {
        let State::Available(update) = self.state() else { return };
        let keep = self.keep_dir.clone();
        self.run(State::Installing, move || {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            farm_update::install(&update, &exe, &keep).map(State::Ready)
        });
    }

    fn run(&mut self, busy: State, job: impl FnOnce() -> Result<State, String> + Send + 'static) {
        self.state = Arc::new(Mutex::new(busy));
        let state = Arc::clone(&self.state);
        let started = thread::Builder::new().name("updates".into()).spawn(move || {
            let result = job().unwrap_or_else(State::Failed);
            if let Ok(mut s) = state.lock() {
                *s = result;
            }
        });
        if started.is_err() {
            self.state = Arc::new(Mutex::new(State::Failed("Die Suche ließ sich nicht starten.".into())));
        }
    }
}

/// Beschriftung des Knopfs im Startmenü.
pub fn menu_label(enabled: bool, state: &State) -> String {
    match state {
        State::Available(u) => format!("Update auf {} verfügbar", u.version),
        State::Ready(_) => "Update fertig: neu starten".into(),
        _ if enabled => "Updates: an".into(),
        _ => "Updates: aus".into(),
    }
}

/// Ein Satz zum Stand auf der Update-Seite.
pub fn status_line(enabled: bool, state: &State) -> String {
    match state {
        _ if !enabled => format!("Du spielst Version {VERSION}. Die Suche ist aus."),
        State::Idle => format!("Du spielst Version {VERSION}."),
        State::Checking => "Suche nach einer neuen Fassung …".into(),
        State::Current => format!("Version {VERSION} ist die neueste."),
        State::Available(u) if u.notes.is_empty() => format!("Version {} ist da ({} MB).", u.version, megabytes(u.file.size)),
        State::Available(u) => format!("Version {} ist da ({} MB). {}", u.version, megabytes(u.file.size), u.notes),
        State::Installing => "Wird geladen und geprüft. Das dauert je nach Leitung einen Moment …".into(),
        State::Ready(_) => "Fertig. Die neue Fassung startet nach dem Neustart, deine Spielstände bleiben.".into(),
        State::Failed(why) => why.clone(),
    }
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_are_off_until_the_player_switches_them_on() {
        let dir = tempfile::tempdir().unwrap();
        let mut u = Updates::new(dir.path());
        assert!(!u.enabled());
        u.on_start();
        u.search();
        u.install();
        assert_eq!(u.state(), State::Idle, "ohne Zustimmung keine Anfrage");
        assert!(!dir.path().join("update.json").exists());
    }

    #[test]
    fn a_broken_settings_file_counts_as_off() {
        let dir = tempfile::tempdir().unwrap();
        for raw in ["", "kein json", "{}", r#"{"enabled":"ja"}"#] {
            std::fs::write(dir.path().join("update.json"), raw).unwrap();
            assert!(!Updates::new(dir.path()).enabled(), "{raw}");
        }
        std::fs::write(dir.path().join("update.json"), r#"{"enabled":true}"#).unwrap();
        assert!(Updates::new(dir.path()).enabled());
    }

    #[test]
    fn the_menu_shows_the_state() {
        assert_eq!(menu_label(false, &State::Idle), "Updates: aus");
        assert_eq!(menu_label(true, &State::Current), "Updates: an");
        assert!(status_line(false, &State::Idle).contains(VERSION));
        assert_eq!(status_line(true, &State::Failed("Grund".into())), "Grund");
    }

    #[test]
    fn the_program_version_is_readable() {
        assert!(Version::parse(VERSION).is_some());
        assert!(["macos", "windows", "linux"].contains(&system()));
    }
}
