//! Austausch des Programms: neue Fassung danebenlegen, alte wegräumen, neue an ihren Platz. Klappt ein Schritt nicht,
//! steht am Ende wieder die alte Fassung da. Spielstände liegen woanders und werden nie angefasst.

use std::fs;
use std::path::{Path, PathBuf};

const MOVE_FIRST: &str = "Bitte zieh Farmeramania zuerst in den Ordner „Programme“ und starte es dort.";
const NOT_WRITABLE: &str = "Hier darf das Spiel sich nicht selbst ersetzen. Lade die neue Fassung bitte von farmeramania.de.";
const FAILED: &str = "Das Update hat nicht geklappt. Die bisherige Fassung ist noch da.";

/// Was ausgetauscht wird: unter macOS das ganze `.app`-Paket, sonst die Programmdatei.
pub fn target_of(exe: &Path) -> Result<PathBuf, String> {
    if !cfg!(target_os = "macos") {
        return Ok(exe.to_path_buf());
    }
    // Direkt aus dem Abbild oder aus der macOS-Quarantäne gestartet: dort lässt sich nichts ersetzen
    if (exe.starts_with("/Volumes") && is_disk_image(exe)) || exe.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err(MOVE_FIRST.into());
    }
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf).ok_or_else(|| NOT_WRITABLE.to_string())
}

/// Ein Abbild erkennt man daran, dass sein Ordner schreibgeschützt ist.
fn is_disk_image(exe: &Path) -> bool {
    exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).and_then(Path::parent).is_some_and(|dir| probe(dir).is_err())
}

fn probe(dir: &Path) -> std::io::Result<()> {
    let file = dir.join(format!(".farmeramania-probe-{}", std::process::id()));
    fs::write(&file, b"")?;
    fs::remove_file(&file)
}

/// Vor dem Download prüfen, ob sich das Programm hier überhaupt ersetzen lässt.
pub fn writable(target: &Path) -> Result<(), String> {
    target.parent().filter(|dir| probe(dir).is_ok()).map(|_| ()).ok_or_else(|| NOT_WRITABLE.to_string())
}

fn log<E: std::fmt::Display>(step: &str) -> impl Fn(E) -> String + '_ {
    move |e| {
        eprintln!("Update: {step}: {e}");
        FAILED.to_string()
    }
}

fn remove(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(_) => Ok(()),
    }
}

pub fn replace(target: &Path, bytes: &[u8], keep_dir: &Path) -> Result<PathBuf, String> {
    let dir = target.parent().ok_or(FAILED)?;
    let staging = dir.join(".farmeramania-update");
    remove(&staging).map_err(log("alte Reste entfernen"))?;
    fs::create_dir(&staging).map_err(log("Zwischenordner"))?;
    let result = unpack(&staging, bytes).and_then(|fresh| swap(target, &fresh, keep_dir));
    let _ = remove(&staging);
    result.map(|()| target.to_path_buf())
}

/// Tauscht `target` gegen `fresh`; die alte Fassung kommt nach `keep_dir` (nur eine wird aufgehoben).
fn swap(target: &Path, fresh: &Path, keep_dir: &Path) -> Result<(), String> {
    let name = target.file_name().ok_or(FAILED)?;
    // Erst im selben Ordner beiseitelegen: das ist ein reines Umbenennen und klappt auch beim laufenden Programm
    let mut aside_name = name.to_os_string();
    aside_name.push(".alt");
    let aside = target.with_file_name(aside_name);
    remove(&aside).map_err(log("alte Sicherung entfernen"))?;
    fs::rename(target, &aside).map_err(log("alte Fassung beiseitelegen"))?;
    if let Err(e) = fs::rename(fresh, target) {
        eprintln!("Update: neue Fassung einsetzen: {e}");
        fs::rename(&aside, target).map_err(log("alte Fassung zurückholen"))?;
        return Err(FAILED.into());
    }
    // In den Datenordner verschieben. Geht das nicht (andere Platte), bleibt sie als „….alt“ liegen.
    let kept = keep_dir.join(name);
    if fs::create_dir_all(keep_dir).is_ok() && remove(&kept).is_ok() {
        let _ = fs::rename(&aside, &kept);
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn unpack(staging: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let fresh = staging.join("Farmeramania.exe");
    fs::write(&fresh, bytes).map_err(log("neue Fassung schreiben"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fresh, fs::Permissions::from_mode(0o755)).map_err(log("Rechte setzen"))?;
    }
    Ok(fresh)
}

/// macOS: das ZIP mit Bordmitteln auspacken und die Signatur des Pakets prüfen.
#[cfg(target_os = "macos")]
fn unpack(staging: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let zip = staging.join("neu.zip");
    fs::write(&zip, bytes).map_err(log("neue Fassung schreiben"))?;
    let run = |program: &str, args: &[&std::ffi::OsStr]| -> Result<(), String> {
        let done = std::process::Command::new(program).args(args).output().map_err(log(program))?;
        if done.status.success() { Ok(()) } else { Err(log(program)(String::from_utf8_lossy(&done.stderr))) }
    };
    run("/usr/bin/ditto", &["-x".as_ref(), "-k".as_ref(), zip.as_os_str(), staging.as_os_str()])?;
    let fresh = staging.join("Farmeramania.app");
    run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref(), fresh.as_os_str()])?;
    Ok(fresh)
}

/// Startet die neue Fassung; der Aufrufer beendet sich danach.
pub fn start(target: &Path) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("/usr/bin/open");
        c.arg("-n").arg(target);
        c
    } else {
        std::process::Command::new(target)
    };
    command.spawn().map(|_| ()).map_err(|e| {
        eprintln!("Update: Neustart: {e}");
        "Das Update ist fertig. Bitte starte Farmeramania neu.".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swapping_keeps_the_old_version_in_the_data_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (target, fresh, keep) = (dir.path().join("Spiel"), dir.path().join("neu"), dir.path().join("daten/vorherige-version"));
        fs::write(&target, "alt").unwrap();
        fs::write(&fresh, "neu").unwrap();
        swap(&target, &fresh, &keep).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "neu");
        assert_eq!(fs::read_to_string(keep.join("Spiel")).unwrap(), "alt");
        // Zweites Update: es bleibt genau eine alte Fassung
        fs::write(&fresh, "neuer").unwrap();
        swap(&target, &fresh, &keep).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "neuer");
        assert_eq!(fs::read_to_string(keep.join("Spiel")).unwrap(), "neu");
        assert_eq!(fs::read_dir(&keep).unwrap().count(), 1);
        assert!(!dir.path().join("Spiel.alt").exists());
    }

    #[test]
    fn a_failed_swap_puts_the_old_version_back() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Spiel");
        fs::write(&target, "alt").unwrap();
        assert!(swap(&target, &dir.path().join("fehlt"), &dir.path().join("k")).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "alt");
    }

    #[test]
    fn an_unreadable_package_changes_nothing() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Farmeramania.app");
        fs::create_dir(&target).unwrap();
        assert!(replace(&target, b"kein zip", &dir.path().join("k")).is_err());
        assert!(target.is_dir());
        assert!(!dir.path().join(".farmeramania-update").exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_replaces_the_whole_app_but_not_from_quarantine() {
        assert_eq!(target_of(Path::new("/Applications/Farmeramania.app/Contents/MacOS/Farmeramania")), Ok(PathBuf::from("/Applications/Farmeramania.app")));
        assert!(target_of(Path::new("/private/var/folders/x/AppTranslocation/1/d/Farmeramania.app/Contents/MacOS/Farmeramania")).is_err());
        assert!(target_of(Path::new("/Volumes/Farmeramania/Farmeramania.app/Contents/MacOS/Farmeramania")).is_err());
        assert!(target_of(Path::new("/tmp/farm-client")).is_err());
    }

    #[test]
    fn a_missing_folder_is_not_writable() {
        assert!(writable(Path::new("/gibt/es/nicht/Spiel")).is_err());
        let dir = tempfile::tempdir().unwrap();
        assert!(writable(&dir.path().join("Spiel")).is_ok());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0, "die Schreibprobe räumt hinter sich auf");
    }
}
