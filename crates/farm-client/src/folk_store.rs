//! Speichert die Beziehungen zu den Figuren in einer eigenen Datei neben dem Spielstand (nie im Spielstand selbst, der geht
//! online zum Server). Atomar geschrieben; eine beschädigte Datei wird nie überschrieben, sondern das Spiel startet mit
//! leerem Gedächtnis und meldet es.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use farm_folk::bond::FolkBook;

/// `…/save.json` → `…/save.folk.json`
pub fn path_for(save: &Path) -> PathBuf {
    let stem = save.file_stem().and_then(|s| s.to_str()).unwrap_or("save");
    save.with_file_name(format!("{stem}.folk.json"))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    Book(FolkBook),
    /// Es gab noch keine Datei.
    Fresh,
    /// Die Datei ist unlesbar: nicht überschreiben!
    Broken(String),
}

pub fn load(path: &Path) -> Loaded {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(book) => Loaded::Book(book),
            Err(e) => Loaded::Broken(e.to_string()),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Loaded::Fresh,
        Err(e) => Loaded::Broken(e.to_string()),
    }
}

pub fn save(path: &Path, book: &FolkBook) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(book).map_err(io::Error::other)?)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_folk::agent::Role;
    use farm_folk::bond::Bond;

    #[test]
    fn the_file_sits_next_to_the_save() {
        assert_eq!(path_for(Path::new("/x/save.json")), PathBuf::from("/x/save.folk.json"));
        assert_eq!(path_for(Path::new("/x/save.import.json")), PathBuf::from("/x/save.import.folk.json"));
    }

    #[test]
    fn a_book_round_trips_and_a_missing_file_is_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("save.folk.json");
        assert_eq!(load(&path), Loaded::Fresh);
        let mut book = FolkBook::default();
        let mut bond = Bond::new(Role::Farmer, "Otto".into(), "Bauer Otto.".into());
        bond.talked(3);
        book.set_garden(1, vec![bond]);
        save(&path, &book).unwrap();
        assert_eq!(load(&path), Loaded::Book(book));
        assert!(!dir.path().join("save.folk.json.tmp").exists());
    }

    #[test]
    fn a_broken_file_is_reported_and_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("save.folk.json");
        fs::write(&path, "{kaputt").unwrap();
        assert!(matches!(load(&path), Loaded::Broken(_)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{kaputt", "load verändert nichts");
    }
}
