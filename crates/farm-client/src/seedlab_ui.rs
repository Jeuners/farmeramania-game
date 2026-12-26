//! Saatstube (Fenster, Taste K): Reiter Kreuzen, Sortenbuch, Schau. Hier liegen Zustand, Geometrie, Treffer und die
//! reine Auswahl-Logik (testbar); Zeichnen und Klicks stehen in `seedlab_window.rs`.

use farm_core::{is_breedable, Catalog, Genome, GameState, Parent, Variety};

use crate::modal::{inside, Rect};

pub const CARD_W: f32 = 960.0;
pub const CARD_H: f32 = 650.0;
const PAD: f32 = 24.0;
const TABS_Y: f32 = 78.0;
const TAB_W: f32 = 150.0;
const TAB_H: f32 = 36.0;
const CONTENT_Y: f32 = 132.0;
pub const CELL_W: f32 = 132.0;
pub const CELL_H: f32 = 104.0;
const GAP: f32 = 8.0;
const COLS: usize = 3;
const LIST_W: f32 = COLS as f32 * CELL_W + (COLS as f32 - 1.0) * GAP;
const SLOT_W: f32 = 196.0;
const SLOT_H: f32 = 150.0;
const BUTTON_H: f32 = 48.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Cross,
    Book,
    Show,
}

pub const TABS: [(Tab, &str); 3] = [(Tab::Cross, "Kreuzen"), (Tab::Book, "Sortenbuch"), (Tab::Show, "Schau")];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    #[default]
    Mother,
    Father,
}

/// Zustand des Fensters (nur Anzeige; Regeln entscheidet der Kern).
#[derive(Debug, Clone, Default)]
pub struct SeedlabWindow {
    pub tab: Tab,
    pub side: Side,
    pub mother: Option<Parent>,
    pub father: Option<Parent>,
    pub scroll: f32,
    pub book_pick: Option<u32>,
    pub show_pick: Vec<u32>,
    /// Laufende Umbenennung: Text im Eingabefeld.
    pub renaming: Option<String>,
    /// Erster Klick auf „Verwerfen“ fragt nach; der zweite streicht.
    pub confirm_discard: Option<u32>,
}

impl SeedlabWindow {
    /// Elternteil in die aktive Seite setzen; danach ist die andere Seite dran.
    pub fn choose(&mut self, parent: Parent) {
        match self.side {
            Side::Mother => {
                self.mother = Some(parent);
                self.side = Side::Father;
            }
            Side::Father => {
                self.father = Some(parent);
                self.side = Side::Mother;
            }
        }
    }

    pub fn toggle_show_pick(&mut self, id: u32) {
        if let Some(i) = self.show_pick.iter().position(|&p| p == id) {
            self.show_pick.remove(i);
        } else if self.show_pick.len() < farm_core::MAX_ENTRIES {
            self.show_pick.push(id);
        }
    }

    /// Verworfene oder nicht mehr ausstellbare Sorten aus der Auswahl nehmen.
    pub fn tidy(&mut self, state: &GameState) {
        let lab = &state.seedlab;
        self.show_pick.retain(|id| lab.variety(*id).is_some_and(|v| v.showpieces > 0));
        if self.book_pick.is_some_and(|id| lab.variety(id).is_none()) {
            self.book_pick = None;
        }
        for slot in [&mut self.mother, &mut self.father] {
            if matches!(slot, Some(Parent::Variety(id)) if lab.variety(*id).is_none()) {
                *slot = None;
            }
        }
    }
}

/// Ein Eintrag der Elternliste.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub parent: Parent,
    /// Katalogpflanze (Aussehen, Ware).
    pub base: String,
    pub genome: Option<Genome>,
    pub generation: u8,
    /// Ab welchem Level die Pflanze kreuzbar ist (0 bei eigenen Sorten).
    pub level: u32,
}

/// Eltern zur Auswahl: erst die eigenen Sorten (neueste zuerst), dann alle kreuzbaren Pflanzen nach Level.
pub fn candidates(state: &GameState, catalog: &Catalog) -> Vec<Candidate> {
    let mut list: Vec<Candidate> = state
        .seedlab
        .varieties
        .iter()
        .rev()
        .map(|v| Candidate { parent: Parent::Variety(v.id), base: v.base.clone(), genome: Some(v.genome), generation: v.generation, level: 0 })
        .collect();
    let mut plants: Vec<&farm_core::Item> = catalog.items().iter().filter(|i| is_breedable(i)).collect();
    plants.sort_by(|a, b| (a.required_level, &a.id).cmp(&(b.required_level, &b.id)));
    list.extend(plants.into_iter().map(|i| Candidate { parent: Parent::Plant(i.id.clone()), base: i.id.clone(), genome: None, generation: 0, level: i.required_level }));
    list
}

/// Katalogpflanze und Genom eines Elternteils (für Bild und Name).
pub fn parent_look(state: &GameState, parent: &Parent) -> Option<(String, Option<Genome>, u8)> {
    match parent {
        Parent::Plant(id) => Some((id.clone(), None, 0)),
        Parent::Variety(id) => state.seedlab.variety(*id).map(|v| (v.base.clone(), Some(v.genome), v.generation)),
    }
}

/// Sorten mit Prachtexemplar (für die Schau), seltenste zuerst.
pub fn showable(state: &GameState) -> Vec<&Variety> {
    let mut list: Vec<&Variety> = state.seedlab.varieties.iter().filter(|v| v.showpieces > 0).collect();
    list.sort_by_key(|v| (std::cmp::Reverse(v.genome.trait_keys().len()), std::cmp::Reverse(v.generation), v.id));
    list
}

// ---------- Geometrie ----------

pub struct Layout {
    pub card: Rect,
    pub tabs: Vec<Rect>,
    /// Liste links (Elternwahl, Sortenbuch, Schau-Auswahl): sichtbarer Bereich.
    pub list: Rect,
    /// Rechte Seite.
    pub panel: Rect,
    pub mother: Rect,
    pub father: Rect,
    /// Hauptknopf (Kreuzen / Pflanzen / Ausstellen).
    pub action: Rect,
    /// Zweitknöpfe im Sortenbuch: Umbenennen, Als Mutter, Verwerfen.
    pub secondary: [Rect; 3],
    /// Ausstellungsplätze der Schau.
    pub exhibits: [Rect; 3],
}

pub fn layout(card: Rect) -> Layout {
    let (cx, cy, cw, ch) = card;
    let tabs = (0..TABS.len()).map(|i| (cx + PAD + i as f32 * (TAB_W + GAP), cy + TABS_Y, TAB_W, TAB_H)).collect();
    let top = cy + CONTENT_Y;
    let list = (cx + PAD, top, LIST_W, ch - CONTENT_Y - PAD);
    let px = list.0 + LIST_W + 32.0;
    let panel = (px, top, cx + cw - PAD - px, ch - CONTENT_Y - PAD);
    let mother = (px, top, SLOT_W, SLOT_H);
    let father = (panel.0 + panel.2 - SLOT_W, top, SLOT_W, SLOT_H);
    let action = (px + 20.0, panel.1 + panel.3 - BUTTON_H, panel.2 - 40.0, BUTTON_H);
    let third = (panel.2 - 2.0 * GAP) / 3.0;
    let sy = action.1 - BUTTON_H + 4.0 - GAP;
    let secondary = [(px, sy, third, 40.0), (px + third + GAP, sy, third, 40.0), (px + 2.0 * (third + GAP), sy, third, 40.0)];
    let ew = (panel.2 - 2.0 * GAP) / 3.0;
    let ey = top + 92.0;
    let exhibits = [(px, ey, ew, 128.0), (px + ew + GAP, ey, ew, 128.0), (px + 2.0 * (ew + GAP), ey, ew, 128.0)];
    Layout { card, tabs, list, panel, mother, father, action, secondary, exhibits }
}

/// Rechteck des `i`-ten Listeneintrags (ohne Blättern; `scroll` verschiebt nach oben).
pub fn cell(l: &Layout, i: usize, scroll: f32) -> Rect {
    let (col, row) = (i % COLS, i / COLS);
    (l.list.0 + col as f32 * (CELL_W + GAP), l.list.1 + row as f32 * (CELL_H + GAP) - scroll, CELL_W, CELL_H)
}

/// Gesamthöhe einer Liste mit `count` Einträgen.
pub fn content_h(count: usize) -> f32 {
    let rows = count.div_ceil(COLS);
    rows as f32 * (CELL_H + GAP) - if rows > 0 { GAP } else { 0.0 }
}

/// Blätterstand auf ganze Reihen, höchstens so weit, dass die letzte Reihe ganz sichtbar ist.
pub fn clamp_scroll(scroll: f32, count: usize, view_h: f32) -> f32 {
    let rows = count.div_ceil(COLS);
    let fit = ((view_h + GAP) / ROW_STEP).floor().max(1.0) as usize;
    let max = rows.saturating_sub(fit) as f32 * ROW_STEP;
    ((scroll / ROW_STEP).round() * ROW_STEP).clamp(0.0, max)
}

/// Liegt der Eintrag ganz im Listenbereich? Halbe Reihen werden nicht gezeichnet (geblättert wird reihenweise).
pub fn visible(l: &Layout, r: Rect) -> bool {
    r.1 >= l.list.1 - 0.5 && r.1 + r.3 <= l.list.1 + l.list.3 + 0.5
}

/// Blätterschritt: eine Reihe.
pub const ROW_STEP: f32 = CELL_H + GAP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    Tab(Tab),
    Item(usize),
    Mother,
    Father,
    Action,
    Secondary(usize),
    Exhibit(usize),
    Card,
}

pub fn hit(l: &Layout, tab: Tab, count: usize, scroll: f32, p: (f32, f32)) -> Option<Hit> {
    if inside(crate::modal::close_rect(l.card), p) {
        return Some(Hit::Close);
    }
    if let Some(i) = l.tabs.iter().position(|r| inside(*r, p)) {
        return Some(Hit::Tab(TABS[i].0));
    }
    if inside(l.list, p) {
        if let Some(i) = (0..count).find(|&i| inside(cell(l, i, scroll), p)) {
            return Some(Hit::Item(i));
        }
        return Some(Hit::Card);
    }
    if inside(l.action, p) {
        return Some(Hit::Action);
    }
    match tab {
        Tab::Cross => {
            if inside(l.mother, p) {
                return Some(Hit::Mother);
            }
            if inside(l.father, p) {
                return Some(Hit::Father);
            }
        }
        Tab::Book => {
            if let Some(i) = l.secondary.iter().position(|r| inside(*r, p)) {
                return Some(Hit::Secondary(i));
            }
        }
        Tab::Show => {
            if let Some(i) = l.exhibits.iter().position(|r| inside(*r, p)) {
                return Some(Hit::Exhibit(i));
            }
        }
    }
    inside(l.card, p).then_some(Hit::Card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::Command;

    fn rich_at(level: u32) -> (Catalog, GameState) {
        let c = Catalog::embedded().unwrap();
        let mut s = GameState::new(1, 1_000_000_00);
        let mut xp = 0;
        while c.level_for_xp(xp) < level {
            xp = c.level_span(xp).1.unwrap();
        }
        s.xp_centi = xp * 100;
        for i in c.items().iter().filter(|i| is_breedable(i)) {
            s.inventory.insert(i.id.clone(), 50);
        }
        (c, s)
    }

    #[test]
    fn picking_alternates_between_mother_and_father() {
        let mut w = SeedlabWindow::default();
        w.choose(Parent::Plant("wheat".into()));
        w.choose(Parent::Plant("carrot".into()));
        assert_eq!(w.mother, Some(Parent::Plant("wheat".into())));
        assert_eq!(w.father, Some(Parent::Plant("carrot".into())));
        assert_eq!(w.side, Side::Mother);
        w.choose(Parent::Plant("rose".into()));
        assert_eq!(w.mother, Some(Parent::Plant("rose".into())), "dritte Wahl ersetzt wieder die Mutter");
    }

    #[test]
    fn varieties_come_first_in_the_parent_list() {
        let (c, s) = rich_at(50);
        let (s, _) = farm_core::apply(&s, &c, 0, &Command::CrossStart { mother: Parent::Plant("wheat".into()), father: Parent::Plant("rose".into()) }).unwrap();
        let (s, _) = s.settle(&c, 6 * 3600);
        let list = candidates(&s, &c);
        assert_eq!(list[0].parent, Parent::Variety(1));
        assert!(list[0].genome.is_some());
        assert!(list.iter().skip(1).all(|cand| matches!(cand.parent, Parent::Plant(_))));
        assert!(list.windows(2).skip(1).all(|w| w[0].level <= w[1].level), "Pflanzen nach Level");
    }

    #[test]
    fn the_show_pick_holds_at_most_three_and_toggles() {
        let mut w = SeedlabWindow::default();
        for id in 1..=4 {
            w.toggle_show_pick(id);
        }
        assert_eq!(w.show_pick, vec![1, 2, 3]);
        w.toggle_show_pick(2);
        assert_eq!(w.show_pick, vec![1, 3]);
    }

    #[test]
    fn tidy_drops_discarded_varieties() {
        let (c, s) = rich_at(50);
        let (s, _) = farm_core::apply(&s, &c, 0, &Command::CrossStart { mother: Parent::Plant("wheat".into()), father: Parent::Plant("rose".into()) }).unwrap();
        let (s, _) = s.settle(&c, 6 * 3600);
        let mut w = SeedlabWindow { mother: Some(Parent::Variety(1)), book_pick: Some(1), show_pick: vec![1], ..SeedlabWindow::default() };
        w.tidy(&s);
        assert_eq!(w.mother, Some(Parent::Variety(1)), "Sorte gibt es noch");
        assert!(w.show_pick.is_empty(), "ohne Prachtexemplar nicht ausstellbar");
        let (s, _) = farm_core::apply(&s, &c, 0, &Command::VarietyDiscard { variety: 1 }).unwrap();
        w.tidy(&s);
        assert_eq!((w.mother, w.book_pick), (None, None));
    }

    #[test]
    fn the_layout_stays_inside_the_card_on_common_screens() {
        for screen in [(1000.0, 700.0), (1280.0, 800.0), (1400.0, 860.0), (1920.0, 1080.0)] {
            let card = crate::modal::card_rect(CARD_W, CARD_H, screen);
            let l = layout(card);
            let within = |r: Rect| r.0 >= card.0 - 0.01 && r.0 + r.2 <= card.0 + card.2 + 0.01 && r.1 >= card.1 && r.1 + r.3 <= card.1 + card.3 + 0.01;
            for r in l.tabs.iter().chain([&l.list, &l.panel, &l.mother, &l.father, &l.action]).chain(&l.secondary).chain(&l.exhibits) {
                assert!(within(*r), "{screen:?}: {r:?}");
            }
            assert!(l.mother.0 + l.mother.2 < l.father.0, "{screen:?}: Mutter links vom Vater");
            assert!(l.list.0 + l.list.2 < l.panel.0, "Liste links vom Bereich rechts");
            assert!(l.secondary[0].1 + l.secondary[0].3 < l.action.1, "Zweitknöpfe über dem Hauptknopf");
        }
    }

    #[test]
    fn clicks_find_tabs_items_slots_and_buttons() {
        let card = crate::modal::card_rect(CARD_W, CARD_H, (1400.0, 860.0));
        let l = layout(card);
        let centre = |r: Rect| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        assert_eq!(hit(&l, Tab::Cross, 10, 0.0, centre(l.tabs[1])), Some(Hit::Tab(Tab::Book)));
        assert_eq!(hit(&l, Tab::Cross, 10, 0.0, centre(cell(&l, 4, 0.0))), Some(Hit::Item(4)));
        assert_eq!(hit(&l, Tab::Cross, 10, CELL_H + GAP, centre(cell(&l, 4, CELL_H + GAP))), Some(Hit::Item(4)), "mit Blättern");
        assert_eq!(hit(&l, Tab::Cross, 10, 0.0, centre(l.mother)), Some(Hit::Mother));
        assert_eq!(hit(&l, Tab::Cross, 10, 0.0, centre(l.father)), Some(Hit::Father));
        assert_eq!(hit(&l, Tab::Cross, 10, 0.0, centre(l.action)), Some(Hit::Action));
        assert_eq!(hit(&l, Tab::Book, 10, 0.0, centre(l.secondary[2])), Some(Hit::Secondary(2)));
        assert_eq!(hit(&l, Tab::Show, 10, 0.0, centre(l.exhibits[1])), Some(Hit::Exhibit(1)));
        assert_eq!(hit(&l, Tab::Cross, 10, 0.0, centre(crate::modal::close_rect(card))), Some(Hit::Close));
        assert_eq!(hit(&l, Tab::Cross, 10, 0.0, (1.0, 1.0)), None);
    }

    #[test]
    fn scrolling_goes_by_whole_rows_and_stops_with_the_last_row_visible() {
        assert_eq!(clamp_scroll(-10.0, 30, 400.0), 0.0);
        // 30 Einträge = 10 Reihen, 400 px zeigen 3 ganze Reihen → höchstens 7 Reihen weit
        assert_eq!(clamp_scroll(10_000.0, 30, 400.0), 7.0 * ROW_STEP);
        assert_eq!(clamp_scroll(ROW_STEP * 1.4, 30, 400.0), ROW_STEP, "auf ganze Reihen gerundet");
        assert_eq!(clamp_scroll(50.0, 3, 400.0), 0.0, "kurze Liste blättert nicht");
        let card = crate::modal::card_rect(CARD_W, CARD_H, (1400.0, 860.0));
        let l = layout(card);
        let last = cell(&l, 29, clamp_scroll(10_000.0, 30, l.list.3));
        assert!(visible(&l, last), "letzte Reihe ganz sichtbar");
    }
}
