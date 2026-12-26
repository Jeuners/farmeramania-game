//! Farmeramania-Kern: reine Spielregeln und Daten, ohne Ein-/Ausgabe.

mod action;
mod breeding;
mod catalog;
mod error;
mod freight;
mod genome;
mod growth;
mod helper;
mod item;
mod layout;
mod mill;
mod seedlab;
mod show;
mod state;
mod stats;

pub use action::{apply, LATE_GAME_LEVEL, LATE_GAME_XP_FACTOR, TREE_XP_FACTOR, XP_MULTIPLIER, can_place, garden_price_centi, harvest_xp_centi, zone_price_centi, ActionError, Command, Event};
pub use breeding::{BreedJob, BreedRecipe, BreedingRules, PARENTS_PER_BREEDING};
pub use catalog::{Catalog, LoadedCatalog, PackSource, PACK_FILES};
pub use error::DataError;
pub use freight::{freight_have, variety_line, Freight, Order, VARIETY_FREIGHT_LEVEL, VARIETY_LINE_PREFIX};
pub use helper::{next_step, Step};
pub use growth::{GrowthStage, PlotStatus};
pub use item::{Currency, Item, ItemKind, FIELD_ID};
pub use layout::GardenLayout;
pub use mill::{batch_ingredients, max_batches, FeedRecipe, JobProgress, Mill};
pub use state::{GameState, Garden, Plot, Settings, Timestamp};
pub use stats::Stats;
pub use genome::{cross, natural_hue, trait_label, Genome, Pattern, Rng, Size, HUES, HUE_NAMES, PALETTE};
pub use seedlab::{clean_name, cross_slots, is_breedable, quote, unlocks_at, CrossJob, CrossQuote, Parent, Seedlab, Variety, BOOK_SIZE, NAME_MAX, SEEDLAB_LEVEL, WARES_PER_PARENT};
pub use show::{medal_for, next_theme, score, wait_secs, Show, ShowResult, Theme, MAX_ENTRIES, MEDAL_SCORES, SHOW_COOLDOWN_SECS, SHOW_FEE_CENTI};
/// Merkmals-Level und Hilfen der Genetik (für Anzeigen).
pub mod genetics {
    pub use crate::genome::{BUTTERFLY_LEVEL, GLOW_LEVEL, GOLD_LEVEL, PATTERN_LEVEL, SCENT_LEVEL, SIZE_LEVEL, STABLE_GENERATION};
}
