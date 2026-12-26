use thiserror::Error;

#[derive(Debug, Error)]
pub enum DataError {
    #[error("Spieldaten sind kein gültiges JSON: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("doppelte Item-ID `{0}`")]
    DuplicateId(String),
    #[error("doppelte Item-UID {0}")]
    DuplicateUid(u32),
    #[error("doppelte Rezept-ID {0}")]
    DuplicateRecipe(u32),
    #[error("Level-Tabelle ist leer oder nicht aufsteigend")]
    InvalidLevels,
    #[error("Garten-Layout {index} ist nicht rechteckig")]
    InvalidLayout { index: usize },
}
