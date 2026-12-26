use serde::{Deserialize, Serialize};

use crate::Timestamp;

/// Zuchtrezept Stufe 1: vier gleiche Tiere ergeben das erste Kind der Rasse.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BreedRecipe {
    pub parent: String,
    pub child: String,
    pub min_level: u32,
}

/// Allgemeine Zuchtregeln (`breeding.json`, eigene Werte aus `tools/make_starter_pack.py`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BreedingRules {
    pub min_level: u32,
    pub seconds: u32,
    /// Basis-EP je Zucht (vor dem Prototyp-Faktor)
    pub base_xp: u32,
    /// Superfutter je Zuchtstart
    pub superfeed: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawBreeding {
    #[serde(flatten)]
    pub rules: BreedingRules,
    pub recipes: Vec<BreedRecipe>,
}

/// Laufende Zucht (ein Zuchtplatz).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreedJob {
    pub parent: String,
    pub child: String,
    pub started_at: Timestamp,
}

/// Wie viele Elterntiere eine Zucht verbraucht.
pub const PARENTS_PER_BREEDING: u32 = 4;
