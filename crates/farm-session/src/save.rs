use std::fs;
use std::io;
use std::path::Path;

use farm_core::GameState;
use serde::{Deserialize, Serialize};

use crate::SessionError;

pub const SAVE_VERSION: u32 = 1;

#[derive(Serialize)]
struct SaveOut<'a> {
    version: u32,
    state: &'a GameState,
}

#[derive(Deserialize)]
struct SaveIn {
    version: u32,
    state: serde_json::Value,
}

/// `Ok(None)`, wenn es noch keinen Speicherstand gibt. Beschädigte Dateien sind ein Fehler
/// und werden nie überschrieben.
pub fn load(path: &Path) -> Result<Option<GameState>, SessionError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let save: SaveIn = serde_json::from_str(&text).map_err(|e| SessionError::CorruptSave(e.to_string()))?;
    if save.version != SAVE_VERSION {
        return Err(SessionError::UnsupportedVersion(save.version));
    }
    serde_json::from_value(save.state)
        .map(Some)
        .map_err(|e| SessionError::CorruptSave(e.to_string()))
}

/// Atomar: erst in eine Nachbardatei schreiben, dann umbenennen. Ein Absturz mitten im
/// Schreiben lässt den alten Stand intakt.
pub fn store(path: &Path, state: &GameState) -> Result<(), SessionError> {
    let json = serde_json::to_vec_pretty(&SaveOut { version: SAVE_VERSION, state })
        .map_err(|e| SessionError::CorruptSave(e.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)?;
    Ok(())
}
