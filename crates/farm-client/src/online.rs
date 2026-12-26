//! Online-Zugang: merkt Server und Token zwischen den Starts (Datei nur für den Benutzer lesbar).

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub server: String,
    pub token: String,
}

/// `None`, wenn die Datei fehlt oder nicht lesbar ist (dann wird neu angemeldet).
pub fn load(path: &Path) -> Option<Saved> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub fn save(path: &Path, saved: &Saved) -> io::Result<()> {
    fs::write(path, serde_json::to_vec_pretty(saved).map_err(io::Error::other)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Ist der Online-Teil (Server, Dorfplatz) eingeschaltet? Standard: aus, das Spiel läuft vollständig lokal.
/// Einschalten mit `FARM_ONLINE=1`; ein Entwicklerstart mit `FARM_SERVER` schaltet ihn ebenfalls ein.
pub fn enabled() -> bool {
    enabled_from(std::env::var("FARM_ONLINE").ok().as_deref(), std::env::var_os("FARM_SERVER").is_some())
}

pub fn enabled_from(online: Option<&str>, server_given: bool) -> bool {
    server_given || matches!(online.map(|v| v.trim().to_lowercase()).as_deref(), Some("1" | "an" | "on" | "ja" | "true"))
}

/// Einladungscode für die Anmeldung: leer oder nur Leerraum heißt „keiner“.
pub fn invite_arg(input: &str) -> Option<&str> {
    let trimmed = input.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_is_off_unless_switched_on() {
        assert!(!enabled_from(None, false));
        assert!(!enabled_from(Some("0"), false));
        assert!(!enabled_from(Some(""), false));
        assert!(enabled_from(Some("1"), false));
        assert!(enabled_from(Some(" AN "), false));
        assert!(enabled_from(None, true));
    }

    #[test]
    fn saved_login_roundtrips_and_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("online.json");
        let saved = Saved { server: "http://localhost:8787".into(), token: "geheim".into() };
        save(&path, &saved).unwrap();
        assert_eq!(load(&path), Some(saved));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn missing_or_broken_files_mean_no_login() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("fehlt.json")), None);
        let broken = dir.path().join("kaputt.json");
        fs::write(&broken, "{").unwrap();
        assert_eq!(load(&broken), None);
    }
}
