//! Zuchtstation: links die Rassen, rechts die Bühne (4 Elterntiere + Superfutter → Kind), Knopf und Uhr.
//! Die Entscheidungslogik (`plan`) ist rein und getestet; Zeichnen und Klicks hängen daran.

use farm_core::{Catalog, Command, GameState, Timestamp, PARENTS_PER_BREEDING};

use crate::modal::{inside, Rect};

pub const CARD_W: f32 = 800.0;
pub const CARD_H: f32 = 580.0;
const LIST_X: f32 = 24.0;
const LIST_TOP: f32 = 96.0;
const SPECIES_W: f32 = 168.0;
const SPECIES_H: f32 = 66.0;
const GAP: f32 = 8.0;
/// Höhe des Bühneninhalts (Eltern, Superfutter, Sockel samt Beschriftung, siehe `draw_breed_stage`) über dem Knopf.
#[cfg(test)]
const STAGE_CONTENT_H: f32 = 392.0;

/// Eine Rasse der Zuchtliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Species {
    pub parent: String,
    pub child: String,
    pub min_level: u32,
}

/// Alle Zuchtrezepte, nach Level und Name sortiert.
pub fn species(catalog: &Catalog) -> Vec<Species> {
    let rules = catalog.breeding_rules();
    let mut list: Vec<Species> = catalog
        .items()
        .iter()
        .filter_map(|i| catalog.breeding(&i.id))
        .map(|r| Species { parent: r.parent.clone(), child: r.child.clone(), min_level: rules.min_level.max(r.min_level) })
        .collect();
    list.sort_by(|a, b| (a.min_level, &a.parent).cmp(&(b.min_level, &b.parent)));
    list
}

/// Was der große Knopf gerade tut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Start(Command),
    /// Superfutter fehlt, ist aber herstellbar: Rezept in die Mühle stellen.
    MakeFeed(Command),
    Blocked(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub parents_have: u32,
    pub feed_have: u32,
    pub feed_need: u32,
    pub level_ok: bool,
    /// Sekunden bis zur Fertigstellung und Gesamtdauer, wenn gerade (diese oder irgendeine) Zucht läuft.
    pub running: Option<(u64, u64)>,
    /// Das laufende Kind, falls eine Zucht läuft.
    pub running_child: Option<String>,
    pub action: Action,
}

/// Ausgangslage für die gewählte Rasse.
pub fn plan(state: &GameState, catalog: &Catalog, species: &Species, now: Timestamp) -> Plan {
    let rules = catalog.breeding_rules();
    let (view, _) = state.settle(catalog, now);
    let parents_have = view.inventory.get(&species.parent).copied().unwrap_or(0);
    let feed_have = view.feed.get("superfutter").copied().unwrap_or(0);
    let level = state.level(catalog);
    let level_ok = level >= species.min_level;
    let running = state.breeding.as_ref().map(|job| {
        let end = job.started_at + u64::from(rules.seconds);
        (end.saturating_sub(now), u64::from(rules.seconds))
    });
    let running_child = state.breeding.as_ref().map(|j| j.child.clone());
    let feed_recipe = catalog.feed_recipes().iter().find(|r| r.feed == "superfutter");
    let action = if running.is_some() {
        Action::Blocked("Eine Zucht läuft bereits".into())
    } else if !level_ok {
        Action::Blocked(format!("Ab Level {}", species.min_level))
    } else if parents_have < PARENTS_PER_BREEDING {
        Action::Blocked(format!("Es fehlen {} Tiere", PARENTS_PER_BREEDING - parents_have))
    } else if feed_have < rules.superfeed {
        match feed_recipe {
            Some(r) => Action::MakeFeed(Command::MillQueue { recipe: r.id }),
            None => Action::Blocked("Superfutter fehlt".into()),
        }
    } else {
        Action::Start(Command::BreedStart { parent: species.parent.clone() })
    };
    Plan { parents_have, feed_have, feed_need: rules.superfeed, level_ok, running, running_child, action }
}

pub struct Layout {
    pub card: Rect,
    pub species: Vec<Rect>,
    /// Bühne rechts: (x, y, Breite, Höhe)
    pub stage: Rect,
    pub action: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    Species(usize),
    Action,
    Card,
}

pub fn layout(card: Rect, count: usize) -> Layout {
    let species = (0..count)
        .map(|i| {
            let (col, row) = (i % 2, i / 2);
            (card.0 + LIST_X + col as f32 * (SPECIES_W + GAP), card.1 + LIST_TOP + row as f32 * (SPECIES_H + GAP), SPECIES_W, SPECIES_H)
        })
        .collect();
    let stage_x = card.0 + LIST_X + 2.0 * SPECIES_W + GAP + 32.0;
    let stage = (stage_x, card.1 + LIST_TOP, card.0 + card.2 - 24.0 - stage_x, card.3 - LIST_TOP - 24.0);
    let action = (stage.0 + 20.0, stage.1 + stage.3 - 64.0, stage.2 - 40.0, 48.0);
    Layout { card, species, stage, action }
}

pub fn hit(l: &Layout, p: (f32, f32)) -> Option<Hit> {
    if inside(crate::modal::close_rect(l.card), p) {
        return Some(Hit::Close);
    }
    if inside(l.action, p) {
        return Some(Hit::Action);
    }
    if let Some(i) = l.species.iter().position(|r| inside(*r, p)) {
        return Some(Hit::Species(i));
    }
    inside(l.card, p).then_some(Hit::Card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::GameState;

    fn setup() -> (Catalog, Vec<Species>) {
        let c = Catalog::embedded().unwrap();
        let s = species(&c);
        (c, s)
    }

    fn rich() -> GameState {
        let mut s = GameState::new(1, 1_000_000_00);
        s.xp_centi = 100_000_00;
        s
    }

    #[test]
    fn every_breed_recipe_is_listed_once_and_sorted() {
        let (c, list) = setup();
        assert_eq!(list.len(), 12);
        assert!(list.windows(2).all(|w| (w[0].min_level, &w[0].parent) <= (w[1].min_level, &w[1].parent)));
        assert!(list.iter().all(|s| c.item(&s.parent).is_some() && c.item(&s.child).is_some()), "Eltern und Kind sind Items");
    }

    #[test]
    fn the_button_walks_through_what_is_missing() {
        let (c, list) = setup();
        let sp = &list[0];
        let mut s = rich();
        assert_eq!(plan(&s, &c, sp, 0).action, Action::Blocked(format!("Es fehlen {PARENTS_PER_BREEDING} Tiere")));
        s.inventory.insert(sp.parent.clone(), PARENTS_PER_BREEDING);
        assert!(matches!(plan(&s, &c, sp, 0).action, Action::MakeFeed(Command::MillQueue { .. })), "Superfutter herstellen");
        s.feed.insert("superfutter".into(), c.breeding_rules().superfeed);
        assert_eq!(plan(&s, &c, sp, 0).action, Action::Start(Command::BreedStart { parent: sp.parent.clone() }));
    }

    #[test]
    fn a_low_level_blocks_the_breed_and_a_running_breed_blocks_everything() {
        let (c, list) = setup();
        let sp = &list[0];
        let mut s = rich();
        s.xp_centi = 0;
        s.inventory.insert(sp.parent.clone(), 9);
        s.feed.insert("superfutter".into(), 9);
        assert!(matches!(plan(&s, &c, sp, 0).action, Action::Blocked(m) if m.starts_with("Ab Level")));
        let mut s = rich();
        s.inventory.insert(sp.parent.clone(), 9);
        s.feed.insert("superfutter".into(), 9);
        let (s, _) = farm_core::apply(&s, &c, 100, &Command::BreedStart { parent: sp.parent.clone() }).unwrap();
        let p = plan(&s, &c, sp, 160);
        assert_eq!(p.running, Some((u64::from(c.breeding_rules().seconds) - 60, u64::from(c.breeding_rules().seconds))));
        assert!(matches!(p.action, Action::Blocked(_)));
        assert_eq!(p.running_child.as_deref(), Some(sp.child.as_str()));
    }

    #[test]
    fn species_cards_and_the_action_button_do_not_overlap_and_stay_in_the_card() {
        for screen in [(1000.0, 700.0), (1280.0, 800.0), (1400.0, 860.0), (1920.0, 1080.0)] {
            let card = crate::modal::card_rect(CARD_W, CARD_H, screen);
            let l = layout(card, 12);
            for r in l.species.iter().chain([&l.action]) {
                assert!(r.0 >= card.0 && r.0 + r.2 <= card.0 + card.2 && r.1 >= card.1 && r.1 + r.3 <= card.1 + card.3, "{screen:?}: {r:?} im Fenster");
            }
            assert!(l.species.iter().all(|r| r.0 + r.2 < l.stage.0), "Liste links von der Bühne");
            assert!(l.action.3 >= 44.0, "Knopf groß genug");
            assert!(l.stage.1 + STAGE_CONTENT_H <= l.action.1, "{screen:?}: Sockel-Beschriftung über dem Knopf");
        }
    }

    #[test]
    fn clicks_find_species_action_and_close() {
        let card = crate::modal::card_rect(CARD_W, CARD_H, (1400.0, 860.0));
        let l = layout(card, 12);
        let centre = |r: Rect| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        assert_eq!(hit(&l, centre(l.species[3])), Some(Hit::Species(3)));
        assert_eq!(hit(&l, centre(l.action)), Some(Hit::Action));
        let close = crate::modal::close_rect(card);
        assert_eq!(hit(&l, centre(close)), Some(Hit::Close));
        assert_eq!(hit(&l, (1.0, 1.0)), None, "außerhalb der Karte");
    }
}
