use std::collections::{HashMap, VecDeque};

/// Grenzen gegen Missbrauch (Überflutung mit Anfragen oder Anmeldungen).
#[derive(Debug, Clone)]
pub struct Limits {
    /// Anfragen je Spieler und Zeitfenster (Kommandos und Zustandsabfragen getrennt gezählt)
    pub requests_per_window: u32,
    pub window_secs: u64,
    /// Neue Anmeldungen insgesamt je Zeitfenster
    pub registrations_per_window: u32,
    pub registration_window_secs: u64,
    /// Obergrenze für die Zahl der Spieler (Plattenplatz)
    pub max_players: usize,
    /// Nur mit Einladungscode aufnehmen (Betriebsregel; im Server-Programm standardmäßig an).
    pub invite_only: bool,
    /// Versuche mit Einladungscodes je Client und Zeitfenster (Schutz gegen Raten)
    pub invite_tries_per_window: u32,
    pub invite_window_secs: u64,
    /// Warteliste: Eintragungen je Client und Zeitfenster sowie Obergrenze der Liste
    pub waitlist_per_window: u32,
    pub waitlist_window_secs: u64,
    pub waitlist_max: usize,
    /// Öffentliche Adresse der Seite (für Links in Mails), ohne abschließenden Schrägstrich
    pub public_url: String,
    /// Absender und Befehl für ausgehende Mails (siehe `mail`); ohne beides füllt der Server nur den Ausgang
    pub mail_from: Option<String>,
    pub mail_command: Option<String>,
    /// Ordner mit einem importierten Katalog-Paket; ohne Paket gilt der eingebaute Start-Katalog
    pub catalog_dir: Option<std::path::PathBuf>,
    /// Nur die Spiel-Schnittstelle anbieten: keine Hauptseite, keine Rechtsseiten, keine Warteliste, keine Code-Prüfung.
    /// Für den Betrieb hinter einem Tunnel, der alles ungefiltert durchreicht (`FARM_WEB=0`).
    pub game_only: bool,
    /// Dorfplatz-Chat an (`FARM_CHAT=0` schaltet ab; „wer ist da“ bleibt).
    pub chat: bool,
    /// Dorfplatz-Nachrichten je Gerät: (Anzahl, Sekunden) kurz und lang
    pub chat_burst: (u32, u64),
    pub chat_sustained: (u32, u64),
}

impl Default for Limits {
    fn default() -> Self {
        Self { requests_per_window: 60, window_secs: 10, registrations_per_window: 20, registration_window_secs: 600, max_players: 5_000,
            invite_only: false,
            invite_tries_per_window: 10,
            invite_window_secs: 600,
            waitlist_per_window: 5,
            waitlist_window_secs: 600,
            waitlist_max: 20_000,
            public_url: "http://127.0.0.1:8787".to_string(),
            mail_from: None,
            mail_command: None,
            catalog_dir: None,
            game_only: false,
            chat: true,
            chat_burst: (1, 2),
            chat_sustained: (20, 600),
        }
    }
}

/// Gleitendes Zeitfenster je Schlüssel. Die Zeit wird übergeben (Sekunden), damit Tests deterministisch sind.
#[derive(Default)]
pub struct RateLimiter {
    hits: HashMap<String, VecDeque<u64>>,
}

/// Ab so vielen verschiedenen Schlüsseln werden abgelaufene Einträge aufgeräumt.
const PRUNE_AT: usize = 10_000;

impl RateLimiter {
    /// `true`, wenn die Anfrage erlaubt ist (und gezählt wird).
    pub fn allow(&mut self, key: &str, now: u64, limit: u32, window_secs: u64) -> bool {
        if self.hits.len() >= PRUNE_AT {
            self.hits.retain(|_, q| q.back().is_some_and(|&t| now.saturating_sub(t) < window_secs));
        }
        let queue = self.hits.entry(key.to_string()).or_default();
        while queue.front().is_some_and(|&t| now.saturating_sub(t) >= window_secs) {
            queue.pop_front();
        }
        if queue.len() >= limit as usize {
            return false;
        }
        queue.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_up_to_the_limit_then_blocks() {
        let mut r = RateLimiter::default();
        assert!((0..3).all(|_| r.allow("a", 100, 3, 10)));
        assert!(!r.allow("a", 100, 3, 10));
    }

    #[test]
    fn the_window_slides() {
        let mut r = RateLimiter::default();
        for _ in 0..3 {
            r.allow("a", 100, 3, 10);
        }
        assert!(!r.allow("a", 109, 3, 10));
        assert!(r.allow("a", 110, 3, 10), "nach 10 s ist der Platz wieder frei");
    }

    #[test]
    fn keys_are_independent() {
        let mut r = RateLimiter::default();
        assert!(r.allow("a", 0, 1, 10));
        assert!(!r.allow("a", 0, 1, 10));
        assert!(r.allow("b", 0, 1, 10));
    }

    #[test]
    fn old_keys_are_pruned_when_the_map_grows() {
        let mut r = RateLimiter::default();
        for i in 0..PRUNE_AT {
            r.allow(&format!("k{i}"), 0, 1, 10);
        }
        r.allow("neu", 1_000, 1, 10);
        assert!(r.hits.len() < PRUNE_AT);
    }
}
