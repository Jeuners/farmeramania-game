//! Schnittstelle zwischen Client und Spiellogik.
//!
//! Der Client kennt nur [`GameBackend`]. Offline läuft [`LocalBackend`] (Kern im Prozess,
//! Speicherstand in einer Datei). Online kommt später ein Netzwerk-Backend mit derselben
//! Schnittstelle dazu; der Server nutzt dieselben Regeln aus `farm-core`.

mod error;
mod local;
pub mod protocol;
pub mod tls;
mod remote;
pub mod save;
pub mod village;

pub use error::SessionError;
pub use local::LocalBackend;
pub use remote::RemoteBackend;

use farm_core::{ActionError, Command, Event, GameState, Timestamp};

pub trait GameBackend {
    /// Aktueller Spielstand (bei Online-Backends der zuletzt bestätigte).
    fn state(&self) -> &GameState;

    /// Führt ein Kommando aus. `now` ist die Zeit in Sekunden (Unix); die Zeitquelle
    /// gehört dem Aufrufer, damit Tests und Server deterministisch bleiben.
    fn submit(&mut self, now: Timestamp, command: Command) -> Result<Vec<Event>, ActionError>;

    /// Fehler beim Speichern der letzten Aktion, falls aufgetreten (einmalig abholbar).
    /// Ein Speicherfehler lehnt die Aktion nicht ab, darf aber nie verschwiegen werden.
    fn take_persist_error(&mut self) -> Option<SessionError> {
        None
    }

    /// Unterschied Serveruhr minus lokale Uhr in Sekunden (offline 0). Der Client rechnet damit die
    /// Anzeige von Wachstum und Mühle auf die maßgebliche Zeit um.
    fn clock_skew_secs(&self) -> i64 {
        0
    }

    /// Läuft das Spiel auf einem Server? Dann ist ein Zeitraffer nicht möglich.
    fn is_remote(&self) -> bool {
        false
    }
}
