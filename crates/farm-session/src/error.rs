use thiserror::Error;

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("Speicherstand konnte nicht gelesen oder geschrieben werden: {0}")]
    Io(#[from] std::io::Error),
    #[error("Speicherstand ist beschädigt: {0}")]
    CorruptSave(String),
    #[error("Netzwerkfehler: {0}")]
    Network(String),
    #[error("Der Server hat die Anfrage abgelehnt: {0}")]
    Rejected(String),
    #[error("Speicherstand hat Version {0}, diese Version des Spiels kennt sie nicht")]
    UnsupportedVersion(u32),
}
