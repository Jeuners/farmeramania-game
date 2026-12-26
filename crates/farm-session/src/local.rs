use std::path::{Path, PathBuf};
use std::sync::Arc;

use farm_core::{apply, ActionError, Catalog, Command, Event, GameState, Timestamp};

use crate::{save, GameBackend, SessionError};

/// Offline-Backend: Regeln laufen im selben Prozess, Speicherung optional in einer Datei.
pub struct LocalBackend {
    catalog: Arc<Catalog>,
    state: GameState,
    save_path: Option<PathBuf>,
    persist_error: Option<SessionError>,
}

impl LocalBackend {
    pub fn in_memory(catalog: Arc<Catalog>, state: GameState) -> Self {
        Self { catalog, state, save_path: None, persist_error: None }
    }

    /// Lädt den Speicherstand oder startet mit `new_game`, falls noch keiner existiert.
    pub fn open(
        catalog: Arc<Catalog>,
        path: &Path,
        new_game: impl FnOnce() -> GameState,
    ) -> Result<Self, SessionError> {
        let state = match save::load(path)? {
            Some(state) => state,
            None => {
                let state = new_game();
                save::store(path, &state)?;
                state
            }
        };
        Ok(Self { catalog, state, save_path: Some(path.to_path_buf()), persist_error: None })
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
}

impl GameBackend for LocalBackend {
    fn state(&self) -> &GameState {
        &self.state
    }

    fn submit(&mut self, now: Timestamp, command: Command) -> Result<Vec<Event>, ActionError> {
        let (next, events) = apply(&self.state, &self.catalog, now, &command)?;
        self.state = next;
        if let Some(path) = &self.save_path {
            if let Err(e) = save::store(path, &self.state) {
                self.persist_error = Some(e);
            }
        }
        Ok(events)
    }

    fn take_persist_error(&mut self) -> Option<SessionError> {
        self.persist_error.take()
    }
}
