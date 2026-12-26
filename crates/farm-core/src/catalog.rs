use std::collections::HashMap;

use serde::Deserialize;

use crate::item::RawItem;
use crate::breeding::RawBreeding;
use crate::mill::RawMill;
use crate::{BreedRecipe, BreedingRules, DataError, FeedRecipe, GardenLayout, Item};

/// Der eingebaute Start-Katalog: eigene Daten (siehe `tools/make_starter_pack.py`).
const EMBEDDED: &str = include_str!("../data/starter/game_data.json");
const EMBEDDED_MILL: &str = include_str!("../data/starter/mill.json");
const EMBEDDED_BREEDING: &str = include_str!("../data/starter/breeding.json");

/// Dateien eines Katalog-Pakets (Ordner), in dieser Form liest `Catalog::from_dir` sie.
pub const PACK_FILES: [&str; 3] = ["game_data.json", "mill.json", "breeding.json"];

/// Woher der Katalog kommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackSource {
    /// der eingebaute Start-Katalog
    Starter,
    /// ein importiertes Paket aus diesem Ordner
    User(std::path::PathBuf),
}

/// Ergebnis von `Catalog::load`: der Katalog, seine Herkunft und eine Warnung, wenn ein vorhandenes Paket nicht taugte.
#[derive(Debug)]
pub struct LoadedCatalog {
    pub catalog: Catalog,
    pub source: PackSource,
    pub warning: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawData {
    items: Vec<RawItem>,
    levels: Vec<u64>,
    garden_layouts: Vec<Vec<Vec<u8>>>,
}

/// Unveränderliche Regeldaten: Items, Level-Kurve, Garten-Layouts.
#[derive(Debug)]
pub struct Catalog {
    items: Vec<Item>,
    by_id: HashMap<String, usize>,
    by_uid: HashMap<u32, usize>,
    level_thresholds: Vec<u64>,
    layouts: Vec<GardenLayout>,
    feed_recipes: Vec<FeedRecipe>,
    recipe_by_id: HashMap<u32, usize>,
    mill_queue_size: usize,
    /// (Kettenkopf, Stufe) -> Index; Upgrade-Ketten wie `apple` -> `apple_1` -> `apple_2`.
    upgrade_chain: HashMap<(String, u32), usize>,
    breeding_rules: BreedingRules,
    breeding_recipes: HashMap<String, BreedRecipe>,
}

impl Catalog {
    pub fn embedded() -> Result<Self, DataError> {
        Self::from_json(EMBEDDED, EMBEDDED_MILL, EMBEDDED_BREEDING)
    }

    /// Liest ein Katalog-Paket aus einem Ordner (`game_data.json`, `mill.json`, `breeding.json`).
    pub fn from_dir(dir: &std::path::Path) -> Result<Self, String> {
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"));
        let (game, mill, breeding) = (read(PACK_FILES[0])?, read(PACK_FILES[1])?, read(PACK_FILES[2])?);
        Self::from_json(&game, &mill, &breeding).map_err(|e| format!("Katalog-Paket {}: {e}", dir.display()))
    }

    /// Bevorzugt ein importiertes Paket aus `pack_dir`; ohne Paket (Ordner fehlt oder ist leer) der Start-Katalog.
    /// Ist ein Paket vorhanden, aber unbrauchbar, startet das Spiel trotzdem mit dem Start-Katalog und meldet den Grund.
    pub fn load(pack_dir: Option<&std::path::Path>) -> LoadedCatalog {
        let starter = || Self::embedded().expect("der eingebaute Start-Katalog muss laden");
        let Some(dir) = pack_dir.filter(|d| PACK_FILES.iter().any(|f| d.join(f).exists())) else {
            return LoadedCatalog { catalog: starter(), source: PackSource::Starter, warning: None };
        };
        match Self::from_dir(dir) {
            Ok(catalog) => LoadedCatalog { catalog, source: PackSource::User(dir.to_path_buf()), warning: None },
            Err(why) => LoadedCatalog { catalog: starter(), source: PackSource::Starter, warning: Some(format!("Importierter Katalog nicht nutzbar, Start-Katalog geladen: {why}")) },
        }
    }

    pub fn from_json(json: &str, mill_json: &str, breeding_json: &str) -> Result<Self, DataError> {
        let raw: RawData = serde_json::from_str(json)?;
        let breeding: RawBreeding = serde_json::from_str(breeding_json)?;
        let mill: RawMill = serde_json::from_str(mill_json)?;
        let mut recipe_by_id = HashMap::with_capacity(mill.recipes.len());
        for (index, recipe) in mill.recipes.iter().enumerate() {
            if recipe_by_id.insert(recipe.id, index).is_some() {
                return Err(DataError::DuplicateRecipe(recipe.id));
            }
        }
        if raw.levels.is_empty() || raw.levels.windows(2).any(|w| w[0] > w[1]) {
            return Err(DataError::InvalidLevels);
        }
        let mut layouts = Vec::with_capacity(raw.garden_layouts.len());
        for (index, rows) in raw.garden_layouts.into_iter().enumerate() {
            let width = rows.first().map_or(0, Vec::len);
            if rows.iter().any(|r| r.len() != width) {
                return Err(DataError::InvalidLayout { index });
            }
            layouts.push(GardenLayout::new(rows));
        }

        let mut items: Vec<Item> = raw.items.into_iter().map(Item::from).collect();
        if !items.iter().any(|i| i.id == crate::FIELD_ID) {
            items.push(Item::field()); // jeder Katalog hat einen Acker, auch ein importiertes Paket
        }
        let mut by_id = HashMap::with_capacity(items.len());
        let mut by_uid = HashMap::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            if by_id.insert(item.id.clone(), index).is_some() {
                return Err(DataError::DuplicateId(item.id.clone()));
            }
            if by_uid.insert(item.uid, index).is_some() {
                return Err(DataError::DuplicateUid(item.uid));
            }
        }
        let upgrade_chain = items
            .iter()
            .enumerate()
            .filter(|(_, i)| !i.upgrade_to.is_empty())
            .map(|(index, i)| ((i.upgrade_to.clone(), i.upgrade_step), index))
            .collect();
        Ok(Self {
            upgrade_chain,
            breeding_rules: breeding.rules,
            breeding_recipes: breeding.recipes.into_iter().map(|r| (r.parent.clone(), r)).collect(),
            items,
            by_id,
            by_uid,
            level_thresholds: raw.levels,
            layouts,
            feed_recipes: mill.recipes,
            recipe_by_id,
            mill_queue_size: mill.queue_size,
        })
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.by_id.get(id).map(|&i| &self.items[i])
    }

    pub fn item_by_uid(&self, uid: u32) -> Option<&Item> {
        self.by_uid.get(&uid).map(|&i| &self.items[i])
    }

    /// Level 1 beginnt bei 0 XP; `level_thresholds[n]` ist die Schwelle für Level n+1.
    pub fn level_for_xp(&self, xp: u64) -> u32 {
        let reached = self.level_thresholds.partition_point(|&threshold| threshold <= xp);
        reached.max(1) as u32
    }

    /// XP-Bereich des aktuellen Levels: (Schwelle des Levels, Schwelle des nächsten; `None` auf dem höchsten Level).
    pub fn level_span(&self, xp: u64) -> (u64, Option<u64>) {
        let reached = self.level_thresholds.partition_point(|&threshold| threshold <= xp);
        let low = reached.checked_sub(1).and_then(|i| self.level_thresholds.get(i)).copied().unwrap_or(0);
        (low, self.level_thresholds.get(reached).copied())
    }

    /// Preis der billigsten Saat, die man mit Münzen kaufen kann (Hundertstel). Wer weniger hat und nichts besitzt, sitzt fest.
    pub fn cheapest_seed_centi(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| i.kind == crate::ItemKind::Plant && i.is_buyable && !i.is_event_item && i.currency == crate::Currency::Coins)
            .map(|i| i.price_centi())
            .min()
            .unwrap_or(0)
    }

    pub fn max_level(&self) -> u32 {
        self.level_thresholds.len() as u32
    }

    /// Die nächste Upgrade-Stufe des Items, falls es eine gibt.
    pub fn next_upgrade(&self, item: &Item) -> Option<&Item> {
        if item.upgrade_to.is_empty() {
            return None;
        }
        self.upgrade_chain.get(&(item.upgrade_to.clone(), item.upgrade_step + 1)).map(|&i| &self.items[i])
    }

    /// Zuchtrezept (Stufe 1) für ein Elterntier, z. B. `chicken`.
    pub fn breeding(&self, parent: &str) -> Option<&BreedRecipe> {
        self.breeding_recipes.get(parent)
    }

    pub fn breeding_rules(&self) -> &BreedingRules {
        &self.breeding_rules
    }

    pub fn feed_recipes(&self) -> &[FeedRecipe] {
        &self.feed_recipes
    }

    pub fn feed_recipe(&self, id: u32) -> Option<&FeedRecipe> {
        self.recipe_by_id.get(&id).map(|&i| &self.feed_recipes[i])
    }

    /// Wie viele Aufträge die Mühle gleichzeitig annehmen kann.
    pub fn mill_queue_size(&self) -> usize {
        self.mill_queue_size
    }

    pub fn garden_layouts(&self) -> &[GardenLayout] {
        &self.layouts
    }
}
