//! Einladungscodes und Warteliste als Dateien im Unterordner `_admin` des Datenordners.
//!
//! Jede Änderung liest, ändert und schreibt unter einer Dateisperre; so dürfen der laufende Server und die
//! Befehlszeile (`farm-server invite create …`) gleichzeitig arbeiten. Codes werden nur als SHA-256 gespeichert,
//! die Klartext-Codes sieht man genau einmal bei der Erzeugung.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::auth::random_bytes;

pub const ADMIN_DIR: &str = "_admin";
/// Ohne mehrdeutige Zeichen (0/O, 1/I/L).
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const CODE_CHARS: usize = 8;
const PREFIX: &str = "FARM";
const MAX_EMAIL_CHARS: usize = 254;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Invite {
    /// SHA-256 des normalisierten Codes (Hex)
    hash: String,
    #[serde(default)]
    note: String,
    created_at: u64,
    #[serde(default)]
    used_by: Option<String>,
    #[serde(default)]
    used_at: Option<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct InviteFile {
    #[serde(default)]
    invites: Vec<Invite>,
}

fn admin_dir(data: &Path) -> io::Result<PathBuf> {
    let dir = data.join(ADMIN_DIR);
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

/// Führt `f` unter der Dateisperre aus (blockiert, bis die Sperre frei ist).
pub(crate) fn locked<T>(data: &Path, f: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    let dir = admin_dir(data)?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".lock"))?;
    lock.lock()?;
    let result = f(&dir);
    let _ = lock.unlock();
    result
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

pub(crate) fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

fn read_invites(dir: &Path) -> io::Result<InviteFile> {
    match fs::read_to_string(dir.join("invites.json")) {
        Ok(text) => serde_json::from_str(&text).map_err(other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(InviteFile::default()),
        Err(e) => Err(e),
    }
}

fn write_invites(dir: &Path, file: &InviteFile) -> io::Result<()> {
    write_atomic(&dir.join("invites.json"), &serde_json::to_vec_pretty(file).map_err(other)?)
}

/// „farm-abcd efgh“ → `ABCDEFGH`; `None`, wenn es kein gültiger Code sein kann.
pub fn normalize_code(input: &str) -> Option<String> {
    let mut chars: String = input.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_uppercase();
    if chars.len() == PREFIX.len() + CODE_CHARS && chars.starts_with(PREFIX) {
        chars = chars[PREFIX.len()..].to_string();
    }
    (chars.len() == CODE_CHARS && chars.bytes().all(|b| ALPHABET.contains(&b))).then_some(chars)
}

fn code_hash(normalized: &str) -> String {
    Sha256::digest(normalized.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn display_code(chars: &str) -> String {
    format!("{PREFIX}-{}-{}", &chars[..4], &chars[4..])
}

fn random_code() -> io::Result<String> {
    let mut out = String::new();
    while out.len() < CODE_CHARS {
        for byte in random_bytes(16)? {
            // Verwerfen, damit keine Zeichen bevorzugt werden (256 ist kein Vielfaches von 31)
            if usize::from(byte) < ALPHABET.len() * (256 / ALPHABET.len()) && out.len() < CODE_CHARS {
                out.push(char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]));
            }
        }
    }
    Ok(out)
}

/// Erzeugt `count` neue Codes (`FARM-XXXX-XXXX`); nur ihre Hashes werden gespeichert.
pub fn create_invites(data: &Path, count: usize, note: &str, now: u64) -> io::Result<Vec<String>> {
    locked(data, |dir| {
        let mut file = read_invites(dir)?;
        let mut codes = Vec::with_capacity(count);
        while codes.len() < count {
            let chars = random_code()?;
            let hash = code_hash(&chars);
            if file.invites.iter().any(|i| i.hash == hash) {
                continue;
            }
            file.invites.push(Invite { hash, note: note.to_string(), created_at: now, used_by: None, used_at: None });
            codes.push(display_code(&chars));
        }
        write_invites(dir, &file)?;
        Ok(codes)
    })
}

/// (alle Codes, davon benutzt)
pub fn invite_counts(data: &Path) -> io::Result<(usize, usize)> {
    locked(data, |dir| {
        let file = read_invites(dir)?;
        Ok((file.invites.len(), file.invites.iter().filter(|i| i.used_by.is_some()).count()))
    })
}

/// Gibt es diesen Code und ist er noch frei? Verbraucht ihn nicht.
pub fn invite_valid(data: &Path, code: &str) -> io::Result<bool> {
    let Some(normalized) = normalize_code(code) else { return Ok(false) };
    let hash = code_hash(&normalized);
    locked(data, |dir| Ok(read_invites(dir)?.invites.iter().any(|i| i.hash == hash && i.used_by.is_none())))
}

/// Führt `claim` aus, solange der Code gültig ist, und markiert ihn nur dann als benutzt, wenn `claim`
/// einen Spieler (ID) liefert. So verbraucht eine gescheiterte Anmeldung den Code nicht.
/// `Ok(None)`: Code ungültig oder schon benutzt.
pub fn redeem_invite<E>(data: &Path, code: &str, now: u64, claim: impl FnOnce() -> Result<String, E>) -> io::Result<Option<Result<String, E>>> {
    let Some(normalized) = normalize_code(code) else { return Ok(None) };
    let hash = code_hash(&normalized);
    locked(data, |dir| {
        let mut file = read_invites(dir)?;
        let Some(invite) = file.invites.iter_mut().find(|i| i.hash == hash && i.used_by.is_none()) else { return Ok(None) };
        let result = claim();
        if let Ok(player_id) = &result {
            invite.used_by = Some(player_id.clone());
            invite.used_at = Some(now);
            write_invites(dir, &file)?;
        }
        Ok(Some(result))
    })
}

/// E-Mail-Adresse grob prüfen (Form, nicht Zustellbarkeit).
pub fn valid_email(email: &str) -> bool {
    if email.len() < 6 || email.len() > MAX_EMAIL_CHARS || email.matches('@').count() != 1 {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else { return false };
    let local_ok = !local.is_empty()
        && local.len() <= 64
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local.chars().all(|c| c.is_ascii_alphanumeric() || "._+-%".contains(c));
    let labels: Vec<&str> = domain.split('.').collect();
    let domain_ok = labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && labels.last().is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()));
    local_ok && domain_ok
}

pub fn normalize_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

/// Abmelde-Token für einen Eintrag (z. B. für Links in eigenen Nachrichten).
pub fn unsubscribe_token(secret: &[u8], id: &str) -> String {
    crate::token::make(secret, "unsub", id)
}

pub use crate::waitlist::{prune_unconfirmed, confirm, forget_last_mail, mark_mailed, remove, secret, waitlist_add, waitlist_emails, waitlist_entries, Confirmed, Entry, Joined};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_normalize_from_every_spelling() {
        for input in ["FARM-ABCD-EFGH", "farm-abcd-efgh", " abcd efgh ", "ABCDEFGH", "farmabcdefgh"] {
            assert_eq!(normalize_code(input).as_deref(), Some("ABCDEFGH"), "{input:?}");
        }
        for bad in ["", "FARM-AB", "ABCDEFG", "FARM-ABCD-EFGH-IJKL", "FARM-0000-1111", "FARM-ABCD-EFG!", "ABCD EFGO"] {
            assert_eq!(normalize_code(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn emails_are_checked_for_shape() {
        for ok in ["a@example.org", "erna.muster+farm@sub.example.co.uk", "x_y-z%1@ex-ample.de"] {
            assert!(valid_email(ok), "{ok}");
        }
        for bad in ["", "a@b", "a@b.c", "@example.org", "a@@example.org", "a b@example.org", "a@-example.org", "a@example-.org", "a..b@example.org", ".a@example.org", "a@example.o1", "ä@example.org"] {
            assert!(!valid_email(bad), "{bad}");
        }
    }

    #[test]
    fn emails_are_trimmed_and_lowercased() {
        assert_eq!(normalize_email("  Erna@Example.ORG "), "erna@example.org");
    }

    #[test]
    fn generated_codes_only_use_the_clear_alphabet() {
        for _ in 0..200 {
            assert!(random_code().unwrap().bytes().all(|b| ALPHABET.contains(&b)));
        }
    }

    #[test]
    fn a_failed_claim_leaves_the_code_unused() {
        let dir = tempfile::tempdir().unwrap();
        let code = create_invites(dir.path(), 1, "", 1).unwrap().remove(0);
        let failed = redeem_invite::<&str>(dir.path(), &code, 2, || Err("kaputt")).unwrap();
        assert_eq!(failed, Some(Err("kaputt")));
        assert!(invite_valid(dir.path(), &code).unwrap());
        let ok = redeem_invite::<&str>(dir.path(), &code, 3, || Ok("p1".into())).unwrap();
        assert_eq!(ok, Some(Ok("p1".to_string())));
        assert!(!invite_valid(dir.path(), &code).unwrap());
        assert_eq!(redeem_invite::<&str>(dir.path(), &code, 4, || Ok("p2".into())).unwrap(), None);
    }
}
