//! Plattformspezifisches: wo Spielstände liegen und welche Systemschriften es gibt (macOS, Windows, Linux).

use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

pub fn current_os() -> Os {
    if cfg!(target_os = "macos") {
        Os::Mac
    } else if cfg!(windows) {
        Os::Windows
    } else {
        Os::Linux
    }
}

/// Datenordner des Spiels (Spielstände, Katalog-Paket). `env` liest Umgebungsvariablen.
pub fn data_dir(os: Os, env: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
    let join = |base: Option<OsString>, rest: &str| base.map(|b| PathBuf::from(b).join(rest));
    let found = match os {
        Os::Mac => join(env("HOME"), "Library/Application Support/Farmeramania"),
        Os::Windows => join(env("APPDATA"), "Farmeramania").or_else(|| join(env("USERPROFILE"), "Farmeramania")),
        Os::Linux => join(env("XDG_DATA_HOME"), "farmeramania").or_else(|| join(env("HOME"), ".local/share/farmeramania")),
    };
    found.unwrap_or_else(|| PathBuf::from("."))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    Body,
    Bold,
    Display,
}

/// Kandidaten für Systemschriften, bevorzugte zuerst; fehlt alles, nimmt macroquad seine Standardschrift.
pub fn font_candidates(os: Os, kind: FontKind) -> &'static [&'static str] {
    match (os, kind) {
        (Os::Mac, FontKind::Body) => &["/System/Library/Fonts/Supplemental/Arial.ttf"],
        (Os::Mac, FontKind::Bold) => &["/System/Library/Fonts/Supplemental/Arial Bold.ttf"],
        (Os::Mac, FontKind::Display) => &["/System/Library/Fonts/Supplemental/Georgia Bold.ttf"],
        (Os::Windows, FontKind::Body) => &["C:\\Windows\\Fonts\\arial.ttf", "C:\\Windows\\Fonts\\segoeui.ttf"],
        (Os::Windows, FontKind::Bold) => &["C:\\Windows\\Fonts\\arialbd.ttf", "C:\\Windows\\Fonts\\segoeuib.ttf"],
        (Os::Windows, FontKind::Display) => &["C:\\Windows\\Fonts\\georgiab.ttf", "C:\\Windows\\Fonts\\arialbd.ttf"],
        (Os::Linux, FontKind::Body) => &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"],
        (Os::Linux, FontKind::Bold | FontKind::Display) => &["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"],
    }
}

/// Erster vorhandener Kandidat.
pub fn first_existing(paths: &[&str]) -> Option<PathBuf> {
    paths.iter().map(PathBuf::from).find(|p| p.is_file())
}

/// Öffnet eine Adresse im Standardbrowser.
pub fn open_url(url: &str) -> Result<(), String> {
    let mut command = match current_os() {
        Os::Mac => std::process::Command::new("/usr/bin/open"),
        Os::Windows => {
            let mut c = std::process::Command::new("rundll32");
            c.arg("url.dll,FileProtocolHandler");
            c
        }
        Os::Linux => std::process::Command::new("xdg-open"),
    };
    command.arg(url).spawn().map(|_| ()).map_err(|_| format!("Der Browser ließ sich nicht öffnen. Adresse: {url}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| OsString::from(v))
    }

    #[test]
    fn each_system_uses_its_own_data_folder() {
        assert_eq!(data_dir(Os::Mac, &env(&[("HOME", "/Users/a")])), PathBuf::from("/Users/a/Library/Application Support/Farmeramania"));
        assert_eq!(data_dir(Os::Windows, &env(&[("APPDATA", "C:\\Users\\k\\AppData\\Roaming")])), PathBuf::from("C:\\Users\\k\\AppData\\Roaming").join("Farmeramania"));
        assert_eq!(data_dir(Os::Linux, &env(&[("HOME", "/home/k")])), PathBuf::from("/home/k/.local/share/farmeramania"));
        assert_eq!(data_dir(Os::Linux, &env(&[("XDG_DATA_HOME", "/x"), ("HOME", "/home/k")])), PathBuf::from("/x/farmeramania"));
    }

    #[test]
    fn windows_falls_back_to_the_profile_and_everything_to_the_current_folder() {
        assert_eq!(data_dir(Os::Windows, &env(&[("USERPROFILE", "C:\\Users\\k")])), PathBuf::from("C:\\Users\\k").join("Farmeramania"));
        assert_eq!(data_dir(Os::Windows, &env(&[])), PathBuf::from("."));
    }

    #[test]
    fn every_system_has_candidates_for_every_font_kind() {
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            for kind in [FontKind::Body, FontKind::Bold, FontKind::Display] {
                assert!(!font_candidates(os, kind).is_empty());
            }
        }
    }

    #[test]
    fn the_first_existing_candidate_wins_and_missing_ones_give_none() {
        assert_eq!(first_existing(&["/gibt/es/nicht.ttf"]), None);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.ttf");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(first_existing(&["/gibt/es/nicht.ttf", file.to_str().unwrap()]), Some(file));
    }
}
