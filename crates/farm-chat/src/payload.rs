//! Inhalt einer Chat-Nachricht (innerhalb der MLS-Verschlüsselung).
//!
//! Neben der MLS-Signatur unterschreibt der Absender Gruppe, Kennung und Text noch einmal einzeln
//! ([`farm_session::village::signed_text`]). Damit kann ein Empfänger eine Nachricht melden und der Betreiber prüfen,
//! dass sie wirklich so geschrieben wurde – ohne dass der Server sonst etwas lesen kann.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payload {
    pub v: u8,
    /// Nachrichtenkennung
    pub c: String,
    /// Text
    pub t: String,
    /// Signatur über `signed_text(gruppe, c, t)` (Base64)
    pub s: String,
}

/// Text säubern: Steuerzeichen raus, Leerraum an den Rändern weg, höchstens `max` Zeichen.
pub fn clean(text: &str, max: usize) -> String {
    let single: String = text.chars().map(|c| if c == '\n' || c == '\t' { ' ' } else { c }).filter(|c| !c.is_control()).collect();
    single.trim().chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning_removes_control_characters_and_limits_the_length() {
        assert_eq!(clean("  Moin\u{7}\nDorf  ", 200), "Moin Dorf");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(clean("\u{1b}[31m", 10), "[31m");
    }
}
