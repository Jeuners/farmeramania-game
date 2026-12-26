//! Wie die Figuren-KI eingerichtet wird: Umgebung (`FARM_OLLAMA`, `FARM_OLLAMA_MODEL`) vor Datei (`ai.json`) vor Standard
//! (lokales Ollama, Modell automatisch). Das legt nur fest, *wohin* verbunden würde: Beim Spielstart ist die KI immer aus,
//! erst „Mit KI reden“ im Gespräch startet sie. Ohne erreichbares Ollama bleibt alles bei Vorlagen.

use std::path::Path;

use farm_folk::ollama::OllamaClient;
use serde::{Deserialize, Serialize};

pub const DEFAULT_URL: &str = "http://127.0.0.1:11434";

/// Inhalt von `ai.json` im Datenordner des Spiels; alles optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiFile {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiChoice {
    Off,
    On { url: String, model: Option<String> },
}

fn filled(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

/// Entscheidet, ob und wohin die KI angebunden wird. Eine leere `FARM_OLLAMA` schaltet sie aus.
pub fn resolve(env_url: Option<&str>, env_model: Option<&str>, file: Option<&AiFile>) -> AiChoice {
    let model = filled(env_model).or_else(|| file.and_then(|f| filled(f.model.as_deref())));
    match env_url {
        Some(url) => match filled(Some(url)) {
            Some(url) => AiChoice::On { url, model },
            None => AiChoice::Off,
        },
        None => {
            if file.and_then(|f| f.enabled) == Some(false) {
                return AiChoice::Off;
            }
            let url = file.and_then(|f| filled(f.url.as_deref())).unwrap_or_else(|| DEFAULT_URL.to_string());
            AiChoice::On { url, model }
        }
    }
}

pub fn load_file(path: &Path) -> Option<AiFile> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Startet den Client; `None`, wenn aus oder die Adresse nicht erlaubt ist (dann steht der Grund auf stderr).
pub fn start(choice: &AiChoice) -> Option<OllamaClient> {
    match choice {
        AiChoice::Off => None,
        AiChoice::On { url, model } => {
            let started = match model {
                Some(m) => OllamaClient::new(url, m),
                None => OllamaClient::auto(url),
            };
            started.map_err(|e| eprintln!("Figuren-KI aus: {e}")).ok()
        }
    }
}

/// Umgebung und Datei lesen und entscheiden – ohne etwas zu starten.
pub fn choice_from_environment(file_path: &Path) -> AiChoice {
    let (url, model) = (std::env::var("FARM_OLLAMA").ok(), std::env::var("FARM_OLLAMA_MODEL").ok());
    resolve(url.as_deref(), model.as_deref(), load_file(file_path).as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(url: &str, model: Option<&str>) -> AiChoice {
        AiChoice::On { url: url.into(), model: model.map(str::to_string) }
    }

    #[test]
    fn with_nothing_configured_the_local_ollama_is_tried_with_an_automatic_model() {
        assert_eq!(resolve(None, None, None), on(DEFAULT_URL, None));
    }

    #[test]
    fn an_empty_env_value_switches_the_ai_off_even_if_a_file_says_otherwise() {
        let file = AiFile { enabled: Some(true), url: Some("http://x:1".into()), model: None };
        assert_eq!(resolve(Some(""), None, Some(&file)), AiChoice::Off);
        assert_eq!(resolve(Some("   "), None, None), AiChoice::Off);
    }

    #[test]
    fn the_environment_beats_the_file_and_the_file_beats_the_default() {
        let file = AiFile { enabled: None, url: Some("http://datei:11434".into()), model: Some("datei-modell".into()) };
        assert_eq!(resolve(Some("http://env:11434"), Some("env-modell"), Some(&file)), on("http://env:11434", Some("env-modell")));
        assert_eq!(resolve(Some("http://env:11434"), None, Some(&file)), on("http://env:11434", Some("datei-modell")));
        assert_eq!(resolve(None, None, Some(&file)), on("http://datei:11434", Some("datei-modell")));
        assert_eq!(resolve(None, Some("env-modell"), Some(&file)), on("http://datei:11434", Some("env-modell")));
    }

    #[test]
    fn the_file_can_switch_the_ai_off() {
        let file = AiFile { enabled: Some(false), url: Some("http://x:1".into()), model: None };
        assert_eq!(resolve(None, None, Some(&file)), AiChoice::Off);
    }

    #[test]
    fn blank_values_in_the_file_fall_back_to_the_default() {
        let file = AiFile { enabled: None, url: Some("  ".into()), model: Some("".into()) };
        assert_eq!(resolve(None, None, Some(&file)), on(DEFAULT_URL, None));
    }

    #[test]
    fn the_file_parses_partial_and_broken_content_safely() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai.json");
        assert_eq!(load_file(&path), None);
        std::fs::write(&path, r#"{"model":"gemma3:4b"}"#).unwrap();
        assert_eq!(load_file(&path), Some(AiFile { enabled: None, url: None, model: Some("gemma3:4b".into()) }));
        std::fs::write(&path, "kein json").unwrap();
        assert_eq!(load_file(&path), None);
    }

    #[test]
    fn a_public_address_is_refused_and_does_not_start_a_client() {
        assert!(start(&on("http://example.com", None)).is_none());
        assert!(start(&AiChoice::Off).is_none());
    }
}
