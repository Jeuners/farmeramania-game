//! Bestätigungsmails (Double-Opt-in). Jede Mail landet zuerst als `.eml` im Ausgang (`_admin/outbox`), damit nichts
//! verloren geht; ist `FARM_MAIL_CMD` gesetzt (z. B. `msmtp -t`), wird sie zusätzlich dorthin übergeben.
//! Der Befehl wird ohne Shell gestartet (kein Einschleusen über Adressen), die Mail geht über stdin.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// Alles, was eine ausgehende Mail braucht.
#[derive(Debug, Clone, Default)]
pub struct MailConfig {
    /// Öffentliche Adresse der Seite (für Links in Mails), ohne abschließenden Schrägstrich
    pub public_url: String,
    /// Absender, z. B. `Farmeramania <hallo@example.org>`; ohne ihn wird nur der Ausgang gefüllt
    pub from: Option<String>,
    /// Programm und Argumente, die die Mail über stdin bekommen
    pub command: Option<String>,
}

/// Mail als Text nach RFC 5322 (UTF-8, quoted-printable wäre aufwendiger; 8bit ist für moderne Server üblich).
pub fn confirmation(config: &MailConfig, to: &str, confirm_url: &str, unsubscribe_url: &str, date: &str) -> String {
    let from = config.from.as_deref().unwrap_or("Farmeramania <noreply@localhost>");
    let body = format!(
        "Hallo,\n\nschön, dass du dabei sein möchtest! Bitte bestätige deine Eintragung auf der Warteliste von Farmeramania:\n\n{confirm_url}\n\n\
         Erst mit der Bestätigung bekommst du Nachrichten über neue Einladungen. Wenn du dich nicht eingetragen hast, ignoriere diese Mail einfach – dann passiert nichts.\n\n\
         Du kannst deine Adresse jederzeit wieder austragen:\n{unsubscribe_url}\n\nBis bald\nFarmeramania\n"
    );
    format!(
        "From: {from}\r\nTo: {to}\r\nSubject: =?UTF-8?B?{}?=\r\nDate: {date}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: 8bit\r\nList-Unsubscribe: <{unsubscribe_url}>\r\n\r\n{}",
        base64("Bitte bestätige deine Eintragung – Farmeramania".as_bytes()),
        body.replace('\n', "\r\n")
    )
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(TABLE[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Datum im Mailkopf (RFC 2822, immer UTC).
pub fn rfc2822(secs: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Tage seit 1970 → Datum (Algorithmus von Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{}, {day:02} {} {year} {:02}:{:02}:{:02} +0000", DAYS[(days.rem_euclid(7)) as usize], MONTHS[(month - 1) as usize], rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Legt die Mail im Ausgang ab (sofort, damit nichts verloren geht) und übergibt sie im Hintergrund an den
/// Mailbefehl, falls einer eingestellt ist. Gelingt die Übergabe, verschwindet die Datei aus dem Ausgang.
pub fn deliver(data: &Path, config: &MailConfig, name: &str, message: &str) -> io::Result<()> {
    let outbox = data.join(crate::admin::ADMIN_DIR).join("outbox");
    fs::create_dir_all(&outbox)?;
    let file = outbox.join(format!("{name}.eml"));
    fs::write(&file, message)?;
    let (Some(command), Some(_)) = (config.command.clone(), config.from.as_ref()) else { return Ok(()) };
    let message = message.to_string();
    std::thread::spawn(move || {
        let outcome = (|| -> io::Result<()> {
            let mut words = command.split_whitespace();
            let Some(program) = words.next() else { return Ok(()) };
            let mut child = Command::new(program).args(words).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(message.as_bytes())?;
            }
            let status = child.wait()?;
            if status.success() { fs::remove_file(&file) } else { Err(io::Error::other(format!("Mailbefehl endete mit {status}"))) }
        })();
        if let Err(e) = outcome {
            eprintln!("Mail konnte nicht übergeben werden (bleibt im Ausgang): {e}");
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_match_known_timestamps() {
        assert_eq!(rfc2822(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(rfc2822(1_800_000_000), "Fri, 15 Jan 2027 08:00:00 +0000");
        assert_eq!(rfc2822(1_791_838_640), "Mon, 12 Oct 2026 20:57:20 +0000");
        assert_eq!(rfc2822(951_782_400), "Tue, 29 Feb 2000 00:00:00 +0000", "Schaltjahr");
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn the_confirmation_mail_has_valid_headers_and_both_links() {
        let config = MailConfig { public_url: "https://farm.example".into(), from: Some("Farmeramania <hallo@farm.example>".into()), command: None };
        let mail = confirmation(&config, "erna@example.org", "https://farm.example/bestaetigen?t=abc", "https://farm.example/abmelden?t=xyz", "Mon, 12 Oct 2026 20:00:00 +0000");
        let (head, body) = mail.split_once("\r\n\r\n").unwrap();
        for header in ["From: Farmeramania <hallo@farm.example>", "To: erna@example.org", "MIME-Version: 1.0", "Content-Type: text/plain; charset=UTF-8"] {
            assert!(head.contains(header), "{header}");
        }
        assert!(head.contains("Subject: =?UTF-8?B?") && head.contains("List-Unsubscribe: <https://farm.example/abmelden?t=xyz>"));
        assert!(body.contains("https://farm.example/bestaetigen?t=abc") && body.contains("https://farm.example/abmelden?t=xyz"));
        assert!(!head.contains('\n') || head.matches("\r\n").count() == head.matches('\n').count(), "Kopfzeilen nur mit CRLF");
    }
}
