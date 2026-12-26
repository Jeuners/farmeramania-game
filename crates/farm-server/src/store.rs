use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use farm_core::GameState;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::auth::{random_hex, token_hash};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Spielerdaten nicht lesbar oder schreibbar: {0}")]
    Io(#[from] io::Error),
    #[error("Spielerdatei {0} ist beschädigt: {1}")]
    Corrupt(String, String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: String,
    pub name: String,
    /// SHA-256 des Tokens (Hex)
    pub token_hash: String,
    pub state: GameState,
}

/// Spielerverwaltung: alles im Speicher, jede Änderung sofort atomar als `<id>.json` geschrieben.
pub struct Store {
    dir: PathBuf,
    players: HashMap<String, Player>,
    by_token: HashMap<String, String>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Result<Self, StoreError> {
        fs::create_dir_all(&dir)?;
        let (mut players, mut by_token) = (HashMap::new(), HashMap::new());
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let name = path.display().to_string();
            let text = fs::read_to_string(&path)?;
            let player: Player = serde_json::from_str(&text).map_err(|e| StoreError::Corrupt(name, e.to_string()))?;
            by_token.insert(player.token_hash.clone(), player.id.clone());
            players.insert(player.id.clone(), player);
        }
        Ok(Self { dir, players, by_token })
    }

    /// Legt einen neuen Spieler an; liefert (Spieler-ID, Klartext-Token). Das Token existiert nur hier.
    pub fn register(&mut self, name: &str) -> Result<(String, String), StoreError> {
        let id = random_hex(8)?;
        let token = random_hex(16)?;
        let player = Player { id: id.clone(), name: name.to_string(), token_hash: token_hash(&token), state: GameState::new_game() };
        self.save(&player)?;
        self.by_token.insert(player.token_hash.clone(), id.clone());
        self.players.insert(id.clone(), player);
        Ok((id, token))
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    /// Alle Spieler als (ID, Name), nach Name sortiert.
    pub fn names(&self) -> Vec<(String, String)> {
        let mut names: Vec<(String, String)> = self.players.values().map(|p| (p.id.clone(), p.name.clone())).collect();
        names.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then(a.0.cmp(&b.0)));
        names
    }

    /// Spieler-ID zu einem Namen (Groß-/Kleinschreibung egal); `None`, wenn keiner oder mehrere so heißen.
    pub fn id_by_name(&self, name: &str) -> Option<String> {
        let mut hits = self.players.values().filter(|p| p.name.eq_ignore_ascii_case(name.trim()));
        let first = hits.next()?;
        hits.next().is_none().then(|| first.id.clone())
    }

    pub fn authenticate(&self, token: &str) -> Option<&Player> {
        self.by_token.get(&token_hash(token)).and_then(|id| self.players.get(id))
    }

    /// Ersetzt den Spielstand und schreibt ihn auf die Platte. Schlägt das Schreiben fehl, bleibt der
    /// alte Stand im Speicher erhalten.
    pub fn update_state(&mut self, id: &str, state: GameState) -> Result<(), StoreError> {
        let Some(current) = self.players.get(id) else { return Ok(()) };
        let updated = Player { state, ..current.clone() };
        self.save(&updated)?;
        self.players.insert(id.to_string(), updated);
        Ok(())
    }

    fn save(&self, player: &Player) -> Result<(), StoreError> {
        let path = self.dir.join(format!("{}.json", player.id));
        let tmp = self.dir.join(format!("{}.json.tmp", player.id));
        let json = serde_json::to_vec_pretty(player).map_err(|e| StoreError::Corrupt(player.id.clone(), e.to_string()))?;
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }
}
