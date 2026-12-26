use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::mill::Mill;
use crate::BreedJob;
use crate::{Catalog, Event};

/// Sekunden seit Unix-Epoche. Die Zeit wird immer von außen übergeben, nie intern gelesen.
pub type Timestamp = u64;

/// Ein gepflanztes Objekt; `x`/`y` ist die linke obere Kachel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plot {
    pub item: String,
    pub x: u8,
    pub y: u8,
    pub planted_at: Timestamp,
    /// Nur für Ställe: Zeitpunkt der letzten Fütterung (None = hungrig).
    #[serde(default)]
    pub fed_at: Option<Timestamp>,
    /// Nur für Ställe: nach der Ernte liegt Mist, den man ausmisten kann.
    #[serde(default)]
    pub dirty: bool,
    /// Gedüngt: die Wachstumszeit dieser Runde ist um 5 % kürzer.
    #[serde(default)]
    pub fertilized: bool,
    /// Gegossen: die Wachstumszeit dieser Runde ist um 20 % kürzer.
    #[serde(default)]
    pub watered: bool,
    /// Eigene Sorte aus der Saatstube (nur Aussehen und Sortenbuch; wächst wie die Pflanze in `item`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variety: Option<u32>,
}

/// Anteil, um den Dünger die Wachstumszeit verkürzt (aus dem Pflanzenrechner: 0,05 · T).
const FERTILIZER_SPEEDUP: f64 = 0.05;
/// Anteil, um den Gießen die (schon gedüngte) Wachstumszeit verkürzt (Pflanzenrechner: 0,2 · Restzeit).
const WATER_SPEEDUP: f64 = 0.20;

impl Plot {
    /// Wachstums-/Produktionsdauer dieses Objekts in Sekunden (mit Dünger und Wasser, multiplikativ).
    pub fn growth_secs(&self, item: &crate::Item) -> f64 {
        let mut secs = item.growth_secs;
        if self.fertilized {
            secs *= 1.0 - FERTILIZER_SPEEDUP;
        }
        if self.watered {
            secs *= 1.0 - WATER_SPEEDUP;
        }
        secs
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Garden {
    pub layout: usize,
    pub plots: Vec<Plot>,
    /// Freigeschaltete Zonen (1 = nur die Startzone). Alte Spielstände ohne Angabe: alle offen.
    #[serde(default = "all_zones")]
    pub zones: u8,
}

fn all_zones() -> u8 {
    u8::MAX
}

/// Kompletter Spielstand. Geld und XP sind ganzzahlig in Hundertsteln.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub coins: u64,
    pub xp_centi: u64,
    pub inventory: BTreeMap<String, u32>,
    /// Futterlager der Mühle je Futtertyp.
    #[serde(default)]
    pub feed: BTreeMap<String, u32>,
    #[serde(default)]
    pub mill: Mill,
    /// Laufende Zucht (ein Zuchtplatz).
    #[serde(default)]
    pub breeding: Option<BreedJob>,
    pub garden: Garden,
    /// Frachtaufträge des Zugs.
    #[serde(default)]
    pub freight: crate::Freight,
    /// Weitere gekaufte Gärten (der aktive steht in `garden`).
    #[serde(default)]
    pub other_gardens: Vec<Garden>,
    /// Statistik (Zähler); alte Spielstände starten bei null.
    #[serde(default)]
    pub stats: crate::Stats,
    /// Saatstube (ab Level 50): Sorten, laufende Kreuzungen, Sortenschau.
    #[serde(default)]
    pub seedlab: crate::Seedlab,
    /// Einstellungen des Spielers (online wirksam).
    #[serde(default)]
    pub settings: Settings,
}

/// Einstellungen, die der Server kennen muss.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Eigene Erfolge (Level, seltene Merkmale, Gold in der Schau) als Dorf-Anzeige zeigen.
    #[serde(default = "yes")]
    pub village_news: bool,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self { village_news: true }
    }
}

impl GameState {
    pub fn new(layout: usize, coins_centi: u64) -> Self {
        Self {
            coins: coins_centi,
            xp_centi: 0,
            inventory: BTreeMap::new(),
            feed: BTreeMap::new(),
            mill: Mill::default(),
            breeding: None,
            garden: Garden { layout, plots: Vec::new(), zones: all_zones() },
            freight: crate::Freight::default(),
            other_gardens: Vec::new(),
            stats: crate::Stats::default(),
            seedlab: crate::Seedlab::default(),
            settings: Settings::default(),
        }
    }

    /// Startzustand eines neuen Spiels (Offline und Server gleich): Feld-Garten (Layout 1) mit allen
    /// Zonen frei (gewünscht; der Zonenkauf bleibt als Regel erhalten), 1000 Münzen und 700 XP
    /// (Level 3, Prototyp-Wert, damit mehr als Weizen offen ist).
    pub fn new_game() -> Self {
        let mut state = Self::new(1, 1_000_00);
        state.xp_centi = 700_00;
        state
    }

    /// Beginnt mit nur `zones` freigeschalteten Zonen (neues Spiel: 1).
    pub fn with_zones(mut self, zones: u8) -> Self {
        self.garden.zones = zones;
        self
    }

    /// Das Objekt, das die Kachel (x, y) belegt (bei 2x2 jede der vier Kacheln).
    pub fn plot_at(&self, catalog: &Catalog, x: u8, y: u8) -> Option<&Plot> {
        self.garden.plots.iter().find(|plot| {
            let (w, h) = catalog.item(&plot.item).map_or((1, 1), |i| i.footprint());
            (plot.x..plot.x.saturating_add(w as u8)).contains(&x) && (plot.y..plot.y.saturating_add(h as u8)).contains(&y)
        })
    }

    /// Layouts aller Gärten des Spielers, aufsteigend.
    pub fn owned_layouts(&self) -> Vec<usize> {
        let mut layouts: Vec<usize> = std::iter::once(self.garden.layout)
            .chain(self.other_gardens.iter().map(|g| g.layout))
            .collect();
        layouts.sort_unstable();
        layouts
    }

    pub fn level(&self, catalog: &Catalog) -> u32 {
        catalog.level_for_xp(self.xp_centi / 100)
    }

    /// Schließt alle Mühlenaufträge ab, die bis `now` fertig geworden sind. Der Zustand
    /// wird aus Zeitstempeln berechnet, es läuft kein Takt.
    pub fn settle(&self, catalog: &Catalog, now: Timestamp) -> (GameState, Vec<Event>) {
        let mut next = self.clone();
        let mut events = Vec::new();
        while let Some(&recipe_id) = next.mill.queue.first() {
            let Some(recipe) = catalog.feed_recipe(recipe_id) else {
                next.mill.queue.remove(0); // unbekanntes Rezept (alter Spielstand) verwerfen
                continue;
            };
            let end = next.mill.started_at + u64::from(recipe.seconds);
            if end > now {
                break;
            }
            next.mill.queue.remove(0);
            *next.feed.entry(recipe.feed.clone()).or_insert(0) += recipe.amount;
            events.push(Event::MillFinished { feed: recipe.feed.clone(), amount: recipe.amount });
            next.mill.started_at = end;
        }
        if let Some(job) = next.breeding.clone() {
            let rules = catalog.breeding_rules();
            if job.started_at + u64::from(rules.seconds) <= now {
                *next.inventory.entry(job.child.clone()).or_insert(0) += 1;
                next.xp_centi += u64::from(rules.base_xp) * 100 * crate::action::XP_MULTIPLIER as u64;
                next.breeding = None;
                events.push(Event::BreedFinished { child: job.child });
            }
        }
        crate::seedlab::settle(&mut next, now, &mut events);
        (next, events)
    }
}
