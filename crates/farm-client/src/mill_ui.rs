//! Mühlen-Fenster ohne Zeichnen: Anordnung (Rezeptliste links, Mühle, Stapel und Bestellleiste rechts,
//! Futterleiste unten), Klickziele und die Entscheidungen hinter Knöpfen und Beschriftungen.

use std::collections::BTreeMap;

use farm_core::{batch_ingredients, max_batches, ActionError, Catalog, Event, FeedRecipe, GameState, Timestamp};

use crate::modal::{inside, Rect};
use crate::ui::{S16, S24, S8};

pub const CARD_W: f32 = 1120.0;
pub const CARD_H: f32 = 760.0;
const PAD: f32 = S24;
const HEAD_H: f32 = 96.0;
const LIST_SHARE: f32 = 0.36;
const LIST_MIN_W: f32 = 300.0;
const LIST_MAX_W: f32 = 380.0;
pub const ROW_H: f32 = crate::mill_view::MILL_ROW_H;
const ROW_GAP: f32 = S8;
pub const PAGER_H: f32 = 36.0;
const FEED_H: f32 = 32.0;
pub const STACK_HEAD_H: f32 = 28.0;
const SLOT_H_MAX: f32 = 72.0;
const SLOT_H_MIN: f32 = 52.0;
const SLOT_GAP: f32 = S8;
const SLOT_COLS_MIN: usize = 4;
const SLOT_COLS_MAX: usize = 8;
const SLOT_ROWS_TARGET: usize = 3;
pub const CANCEL_SIZE: f32 = 26.0;
const NOTE_H: f32 = 24.0;
const BUTTON_H: f32 = 48.0;
const QTY_W: f32 = 72.0;
pub const SCENE_MIN_H: f32 = 110.0;
/// Menge bei `×5`.
const FIVE: u32 = 5;

/// Mengenwahl der Bestellleiste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Qty {
    #[default]
    One,
    Five,
    Max,
}

impl Qty {
    pub const ALL: [Qty; 3] = [Qty::One, Qty::Five, Qty::Max];

    pub fn label(self) -> &'static str {
        match self {
            Qty::One => "×1",
            Qty::Five => "×5",
            Qty::Max => "×Max",
        }
    }

    /// Gewünschte Anzahl, bevor Zutaten und Plätze begrenzen.
    pub fn wanted(self, max: u32) -> u32 {
        match self {
            Qty::One => 1,
            Qty::Five => FIVE,
            Qty::Max => max,
        }
    }

    /// Gewünschte Anzahl, höchstens `max`.
    pub fn count(self, max: u32) -> u32 {
        self.wanted(max).min(max)
    }
}

/// Zustand des Fensters zwischen den Bildern.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MillWindow {
    /// Gewähltes Rezept (ID, damit die Wahl beim Umsortieren bleibt)
    pub pick: Option<u32>,
    pub qty: Qty,
    /// Erste sichtbare Zeile der Rezeptliste
    pub first_row: usize,
}

pub struct Layout {
    pub card: Rect,
    /// Kopf der Rezeptliste mit „Rezepte 1–5 von 13“
    pub pager: Rect,
    pub page_up: Rect,
    pub page_down: Rect,
    /// Sichtbare Zeilen der Rezeptliste
    pub rows: Vec<Rect>,
    pub scene: Rect,
    pub stack_head: Rect,
    pub slots: Vec<Rect>,
    /// „×“ je Platz (nur bei wartenden Aufträgen aktiv)
    pub cancels: Vec<Rect>,
    pub note: Rect,
    pub qty: [Rect; 3],
    pub start: Rect,
    pub feed: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    PageUp,
    PageDown,
    /// Zeile auf der sichtbaren Seite
    Row(usize),
    Cancel(usize),
    Slot(usize),
    Qty(Qty),
    Start,
    Card,
}

/// Spalten und Reihen der Stapelplätze.
fn slot_grid(slots: usize) -> (usize, usize) {
    if slots == 0 {
        return (1, 1);
    }
    let cols = slots.div_ceil(SLOT_ROWS_TARGET).clamp(SLOT_COLS_MIN, SLOT_COLS_MAX).min(slots);
    (cols, slots.div_ceil(cols))
}

/// Linke Spalte: Kopf mit Blätterknöpfen und so viele ganze Zeilen, wie bis `bottom` passen.
fn list_part(x: f32, top: f32, w: f32, bottom: f32) -> (Rect, Rect, Rect, Vec<Rect>) {
    let pager = (x, top, w, PAGER_H);
    let page_down = (x + w - PAGER_H, top, PAGER_H, PAGER_H);
    let page_up = (page_down.0 - S8 - PAGER_H, top, PAGER_H, PAGER_H);
    let rows_top = top + PAGER_H + S8;
    let count = (((bottom - rows_top + ROW_GAP) / (ROW_H + ROW_GAP)).floor() as usize).max(1);
    let rows = (0..count).map(|i| (x, rows_top + i as f32 * (ROW_H + ROW_GAP), w, ROW_H)).collect();
    (pager, page_up, page_down, rows)
}

/// Stapelplätze ab `top`, je Platz das „×“ oben rechts.
fn slot_part(area: Rect, slots: usize, slot_h: f32) -> (Vec<Rect>, Vec<Rect>) {
    let (x, top, w, _) = area;
    let (cols, _) = slot_grid(slots);
    let slot_w = (w - (cols - 1) as f32 * SLOT_GAP) / cols as f32;
    let rects: Vec<Rect> = (0..slots)
        .map(|i| (x + (i % cols) as f32 * (slot_w + SLOT_GAP), top + (i / cols) as f32 * (slot_h + SLOT_GAP), slot_w, slot_h))
        .collect();
    let cancels = rects.iter().map(|r| (r.0 + r.2 - CANCEL_SIZE - 4.0, r.1 + 4.0, CANCEL_SIZE, CANCEL_SIZE)).collect();
    (rects, cancels)
}

pub fn layout(card: Rect, slots: usize) -> Layout {
    let (x, y, w, h) = card;
    let top = y + HEAD_H;
    let feed = (x + PAD, y + h - PAD - FEED_H, w - 2.0 * PAD, FEED_H);
    let bottom = feed.1 - S16;
    let list_w = (w * LIST_SHARE).clamp(LIST_MIN_W, LIST_MAX_W);
    let (pager, page_up, page_down, rows) = list_part(x + PAD, top, list_w, bottom);
    let rx = x + PAD + list_w + PAD;
    let rw = x + w - PAD - rx;
    // rechte Spalte von unten nach oben: Knöpfe, Hinweis, Stapel; die Mühle bekommt den Rest
    let button_y = bottom - BUTTON_H;
    let qty = [0.0, 1.0, 2.0].map(|i| (rx + i * (QTY_W + S8), button_y, QTY_W, BUTTON_H));
    let start_x = rx + 3.0 * (QTY_W + S8) + S8;
    let start = (start_x, button_y, rx + rw - start_x, BUTTON_H);
    let note = (rx, button_y - S8 - NOTE_H, rw, NOTE_H);
    let rows_of_slots = slot_grid(slots).1 as f32;
    let fixed = S16 + STACK_HEAD_H + S8 + (rows_of_slots - 1.0) * SLOT_GAP;
    let avail = note.1 - S16 - top;
    let slot_h = ((avail - SCENE_MIN_H - fixed) / rows_of_slots).clamp(SLOT_H_MIN, SLOT_H_MAX);
    let scene = (rx, top, rw, avail - fixed - rows_of_slots * slot_h);
    let stack_head = (rx, scene.1 + scene.3 + S16, rw, STACK_HEAD_H);
    let (slot_rects, cancels) = slot_part((rx, stack_head.1 + STACK_HEAD_H + S8, rw, 0.0), slots, slot_h);
    Layout { card, pager, page_up, page_down, rows, scene, stack_head, slots: slot_rects, cancels, note, qty, start, feed }
}

/// Klickziel; `waiting` = Zahl belegter Plätze (× gibt es nur auf Platz 1 bis waiting-1).
pub fn hit(l: &Layout, p: (f32, f32), used: usize) -> Option<Hit> {
    let buttons = [(crate::modal::close_rect(l.card), Hit::Close), (l.page_up, Hit::PageUp), (l.page_down, Hit::PageDown), (l.start, Hit::Start)];
    if let Some((_, hit)) = buttons.iter().find(|(r, _)| inside(*r, p)) {
        return Some(*hit);
    }
    if let Some(i) = l.qty.iter().position(|r| inside(*r, p)) {
        return Some(Hit::Qty(Qty::ALL[i]));
    }
    if let Some(i) = (1..used.min(l.cancels.len())).find(|&i| inside(l.cancels[i], p)) {
        return Some(Hit::Cancel(i));
    }
    if let Some(i) = l.slots.iter().position(|r| inside(*r, p)) {
        return Some(Hit::Slot(i));
    }
    if let Some(i) = l.rows.iter().position(|r| inside(*r, p)) {
        return Some(Hit::Row(i));
    }
    inside(l.card, p).then_some(Hit::Card)
}

/// Erste Zeile so begrenzen, dass die letzte Seite voll bleibt.
pub fn clamp_first(first: usize, total: usize, visible: usize) -> usize {
    first.min(total.saturating_sub(visible))
}

/// Reihenfolge der Liste: freigeschaltete Rezepte zuerst, dann nach Level und ID.
pub fn ordered(recipes: &[FeedRecipe], level: u32) -> Vec<&FeedRecipe> {
    let mut list: Vec<&FeedRecipe> = recipes.iter().collect();
    list.sort_by_key(|r| (r.min_level > level, r.min_level, r.id));
    list
}

/// Anzeigename des Futters: „Huhn-Futter“, aber „Superfutter“ statt „Superfutter-Futter“.
pub fn feed_label(name: &str) -> String {
    if name.to_lowercase().ends_with("futter") { name.to_string() } else { format!("{name}-Futter") }
}

/// Was „Stapel anwerfen“ gerade tut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// Aufträge, die der Knopf einplant (0 = gesperrt)
    pub count: u32,
    /// Höchstzahl nach Zutaten und freien Plätzen
    pub max: u32,
    /// Grund, warum nichts geht
    pub blocked: Option<String>,
    /// Zutaten für `count` Aufträge
    pub total: Vec<(String, u32)>,
    pub seconds: u64,
}

/// Bestellung für das gewählte Rezept auf dem abgeschlossenen Stand `view`.
pub fn order(view: &GameState, catalog: &Catalog, recipe: &FeedRecipe, qty: Qty) -> Order {
    let max = max_batches(view, catalog, recipe);
    let blocked = if view.level(catalog) < recipe.min_level {
        Some(format!("Ab Level {}", recipe.min_level))
    } else if view.mill.queue.len() >= catalog.mill_queue_size() {
        Some("Stapel voll".to_string())
    } else if max == 0 {
        Some("Zutaten fehlen".to_string())
    } else {
        None
    };
    let count = if blocked.is_some() { 0 } else { qty.count(max) };
    Order { count, max, blocked, total: batch_ingredients(recipe, count), seconds: u64::from(recipe.seconds) * u64::from(count) }
}

/// Beschriftung des großen Knopfs.
pub fn start_label(order: &Order) -> String {
    match &order.blocked {
        Some(why) => why.clone(),
        None => format!("Stapel anwerfen · {}×", order.count),
    }
}

/// Zeile über den Knöpfen: was die Bestellung braucht und wie lange sie dauert.
pub fn order_note(order: &Order, wanted: u32, name: impl Fn(&str) -> String) -> String {
    let wares: Vec<String> = order.total.iter().map(|(ware, n)| format!("{n} {}", name(ware))).collect();
    let base = format!("braucht {} · dauert {}", wares.join(", "), crate::shop::format_clock(order.seconds));
    if order.count > 0 && wanted > order.count { format!("{base} · nur {} möglich", order.count) } else { base }
}

/// Hinweis bei gesperrter Bestellung: was ein einzelner Auftrag braucht.
pub fn per_batch_note(recipe: &FeedRecipe, name: impl Fn(&str) -> String) -> String {
    let wares: Vec<String> = recipe.ingredients.iter().map(|(ware, n)| format!("{n} {}", name(ware))).collect();
    format!("je Auftrag: {} · dauert {}", wares.join(", "), crate::shop::format_clock(u64::from(recipe.seconds)))
}

/// Hover-Text eines Stapelplatzes (leer bei freien Plätzen).
pub fn slot_tip(slot: &Slot, index: usize, name: impl Fn(&str) -> String) -> Vec<String> {
    let clock = crate::shop::format_clock;
    match slot {
        Slot::Running { feed, left, .. } => vec![format!("{} läuft", feed_label(&name(feed))), format!("fertig in {} · läuft bis zum Ende", clock(*left))],
        Slot::Waiting { feed, done_in } => {
            vec![format!("{} · Platz {}", feed_label(&name(feed)), index + 1), format!("fertig in {} · × gibt die Zutaten zurück", clock(*done_in))]
        }
        Slot::Free => Vec::new(),
    }
}

/// Hover-Text einer Rezeptzeile.
pub fn row_tip(recipe: &FeedRecipe, level: u32, max: u32, name: impl Fn(&str) -> String) -> Vec<String> {
    let title = format!("{} · {}", feed_label(&name(&recipe.feed)), crate::shop::format_clock(u64::from(recipe.seconds)));
    let detail = if level < recipe.min_level {
        format!("ab Level {} · du bist Level {level}", recipe.min_level)
    } else if max == 0 {
        "Zutaten fehlen oder Stapel voll".to_string()
    } else {
        format!("noch {max}× möglich (Lager und freie Plätze)")
    };
    vec![title, detail]
}

/// Kurzer Grund für eine abgelehnte Bestellung.
pub fn reason(e: &ActionError) -> String {
    match e {
        ActionError::QueueFull => "Stapel voll".to_string(),
        ActionError::NotEnoughIngredients => "Zutaten fehlen".to_string(),
        ActionError::LevelTooLow { required, .. } => format!("Ab Level {required}"),
        other => other.to_string(),
    }
}

/// Ein Platz des Stapels.
#[derive(Debug, Clone, PartialEq)]
pub enum Slot {
    Running { feed: String, left: u64, frac: f32 },
    Waiting { feed: String, done_in: u64 },
    Free,
}

/// Alle Plätze (mindestens so viele wie die Mühle fasst) auf dem abgeschlossenen Stand `view`.
pub fn slots(view: &GameState, catalog: &Catalog, now: Timestamp) -> Vec<Slot> {
    let queue = &view.mill.queue;
    let finish = view.mill.finish_times(catalog);
    let feed = |id: u32| catalog.feed_recipe(id).map(|r| r.feed.clone()).unwrap_or_default();
    let running = view.mill.running(catalog, now);
    (0..catalog.mill_queue_size().max(queue.len()))
        .map(|i| match (queue.get(i), running) {
            (Some(&id), Some(p)) if i == 0 => Slot::Running { feed: feed(id), left: p.left, frac: p.fraction() },
            (Some(&id), _) => Slot::Waiting { feed: feed(id), done_in: finish[i].saturating_sub(now) },
            (None, _) => Slot::Free,
        })
        .collect()
}

/// „Stapel: 3/12 · fertig in 12:30“
pub fn stack_title(used: usize, size: usize, left: u64) -> String {
    if used == 0 {
        return format!("Stapel: 0/{size} · die Mühle steht still");
    }
    format!("Stapel: {used}/{size} · fertig in {}", crate::shop::format_clock(left))
}

/// „Futter im Lager: Huhn 4 · Kuh 2“
pub fn feed_summary(feed: &BTreeMap<String, u32>, name: impl Fn(&str) -> String) -> String {
    let parts: Vec<String> = feed.iter().filter(|(_, n)| **n > 0).map(|(id, n)| format!("{} {n}", name(id))).collect();
    if parts.is_empty() { "Futter im Lager: noch keins".to_string() } else { format!("Futter im Lager: {}", parts.join(" · ")) }
}

/// Ist mit diesen Ereignissen der Stapel leer geworden? (für das Banner „Stapel fertig“)
pub fn stack_done(events: &[Event], queue_empty: bool) -> bool {
    queue_empty && events.iter().any(|e| matches!(e, Event::MillFinished { .. }))
}

/// Lage eines Hinweises der Größe `size` an `anchor`: darunter, sonst darüber, immer innerhalb von `bounds`.
pub fn tooltip_rect(anchor: Rect, size: (f32, f32), bounds: Rect) -> Rect {
    let w = size.0.min(bounds.2 - 2.0 * S8);
    let x = anchor.0.clamp(bounds.0 + S8, bounds.0 + bounds.2 - S8 - w);
    let below = anchor.1 + anchor.3 + S8;
    let y = if below + size.1 <= bounds.1 + bounds.3 - S8 { below } else { (anchor.1 - S8 - size.1).max(bounds.1 + S8) };
    (x, y, w, size.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modal::{card_rect, close_rect};
    use farm_core::{apply, Command};

    const SCREENS: [(f32, f32); 4] = [(1000.0, 700.0), (1280.0, 800.0), (1400.0, 860.0), (1920.0, 1080.0)];

    fn catalog() -> Catalog {
        Catalog::embedded().unwrap()
    }

    fn stocked(pairs: &[(&str, u32)]) -> GameState {
        let mut s = GameState::new(1, 1_000_000_00);
        s.xp_centi = 100_000_00;
        pairs.iter().for_each(|(w, n)| {
            s.inventory.insert((*w).to_string(), *n);
        });
        s
    }

    fn within(r: Rect, outer: Rect) -> bool {
        r.0 >= outer.0 - 0.01 && r.1 >= outer.1 - 0.01 && r.0 + r.2 <= outer.0 + outer.2 + 0.01 && r.1 + r.3 <= outer.1 + outer.3 + 0.01
    }

    fn apart(a: Rect, b: Rect) -> bool {
        a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1
    }

    fn centre(r: Rect) -> (f32, f32) {
        (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0)
    }

    // ---------- Anordnung ----------

    #[test]
    fn every_part_stays_inside_the_card_without_overlap_at_all_window_sizes() {
        for screen in SCREENS {
            let card = card_rect(CARD_W, CARD_H, screen);
            let l = layout(card, 12);
            let mut parts = vec![l.pager, l.scene, l.stack_head, l.note, l.start, l.feed];
            parts.extend(l.rows.iter().copied());
            parts.extend(l.slots.iter().copied());
            parts.extend(l.qty);
            for r in &parts {
                assert!(within(*r, card), "{screen:?}: {r:?} ragt aus der Karte");
            }
            for (i, a) in parts.iter().enumerate() {
                for b in &parts[i + 1..] {
                    assert!(apart(*a, *b), "{screen:?}: {a:?} überlappt {b:?}");
                }
            }
            assert!(parts.iter().all(|r| apart(*r, close_rect(card))), "{screen:?}: nichts unter dem Schließen-Knopf");
            assert!(l.scene.3 >= SCENE_MIN_H, "{screen:?}: Mühle bleibt sichtbar ({})", l.scene.3);
            assert!(l.rows.len() >= 4, "{screen:?}: mindestens vier Rezepte je Seite");
        }
    }

    #[test]
    fn buttons_are_large_enough_to_hit() {
        for screen in SCREENS {
            let l = layout(card_rect(CARD_W, CARD_H, screen), 12);
            assert!(l.start.3 >= 44.0 && l.start.2 >= 200.0, "{screen:?}: großer Knopf");
            assert!(l.qty.iter().all(|q| q.3 >= 44.0 && q.2 >= 60.0));
            assert!(l.page_up.2 >= 32.0 && l.page_down.2 >= 32.0);
            assert!(l.slots.iter().all(|s| s.3 >= SLOT_H_MIN && s.2 >= 110.0), "{screen:?}: Plätze lesbar");
            for (slot, x) in l.slots.iter().zip(&l.cancels) {
                assert!(within(*x, *slot), "× liegt im Platz");
            }
        }
    }

    #[test]
    fn twelve_slots_form_three_rows_and_small_mills_one_row() {
        assert_eq!(slot_grid(12), (4, 3));
        assert_eq!(slot_grid(3), (3, 1));
        assert_eq!(slot_grid(20), (7, 3));
        assert_eq!(slot_grid(40).0, SLOT_COLS_MAX, "sehr große Mühlen: Spalten gedeckelt");
        assert_eq!(slot_grid(0), (1, 1));
    }

    #[test]
    fn clicks_find_rows_slots_quantities_and_the_start_button() {
        let card = card_rect(CARD_W, CARD_H, (1400.0, 860.0));
        let l = layout(card, 12);
        assert_eq!(hit(&l, centre(close_rect(card)), 3), Some(Hit::Close));
        assert_eq!(hit(&l, centre(l.rows[2]), 3), Some(Hit::Row(2)));
        assert_eq!(hit(&l, centre(l.page_down), 3), Some(Hit::PageDown));
        assert_eq!(hit(&l, centre(l.page_up), 3), Some(Hit::PageUp));
        assert_eq!(hit(&l, centre(l.qty[2]), 3), Some(Hit::Qty(Qty::Max)));
        assert_eq!(hit(&l, centre(l.start), 3), Some(Hit::Start));
        assert_eq!(hit(&l, centre(l.cancels[2]), 3), Some(Hit::Cancel(2)));
        assert_eq!(hit(&l, centre(l.cancels[0]), 3), Some(Hit::Slot(0)), "laufender Auftrag: kein ×");
        assert_eq!(hit(&l, centre(l.cancels[5]), 3), Some(Hit::Slot(5)), "freier Platz: kein ×");
        assert_eq!(hit(&l, (1.0, 1.0), 3), None);
    }

    #[test]
    fn paging_never_scrolls_past_the_last_full_page() {
        assert_eq!(clamp_first(0, 13, 5), 0);
        assert_eq!(clamp_first(20, 13, 5), 8);
        assert_eq!(clamp_first(3, 4, 5), 0, "alles passt: nicht blättern");
    }

    #[test]
    fn tooltips_stay_inside_the_card() {
        for screen in SCREENS {
            let card = card_rect(CARD_W, CARD_H, screen);
            let l = layout(card, 12);
            for anchor in l.slots.iter().chain(&l.rows).chain([&l.start]) {
                let tip = tooltip_rect(*anchor, (320.0, 60.0), card);
                assert!(within(tip, card), "{screen:?}: {tip:?}");
                assert!(apart(tip, *anchor), "{screen:?}: Hinweis verdeckt nicht sein Ziel");
            }
        }
    }

    // ---------- Liste ----------

    #[test]
    fn unlocked_recipes_come_first() {
        let c = catalog();
        let list = ordered(c.feed_recipes(), 5);
        assert_eq!(list.len(), c.feed_recipes().len());
        let first_locked = list.iter().position(|r| r.min_level > 5).unwrap();
        assert!(list[..first_locked].iter().all(|r| r.min_level <= 5));
        assert!(list[first_locked..].iter().all(|r| r.min_level > 5));
        assert!(list[first_locked..].windows(2).all(|w| (w[0].min_level, w[0].id) <= (w[1].min_level, w[1].id)));
    }

    #[test]
    fn feed_names_are_not_doubled() {
        assert_eq!(feed_label("Huhn"), "Huhn-Futter");
        assert_eq!(feed_label("Superfutter"), "Superfutter");
    }

    // ---------- Bestellung ----------

    #[test]
    fn quantities_are_capped_by_what_is_possible() {
        assert_eq!((Qty::One.count(4), Qty::Five.count(4), Qty::Max.count(4)), (1, 4, 4));
        assert_eq!((Qty::One.count(0), Qty::Five.count(9), Qty::Max.count(9)), (0, 5, 9));
    }

    #[test]
    fn the_order_names_the_reason_when_nothing_works() {
        let c = catalog();
        let chicken = c.feed_recipe(1).unwrap();
        assert_eq!(order(&stocked(&[]), &c, chicken, Qty::One).blocked.as_deref(), Some("Zutaten fehlen"));
        let mut novice = stocked(&[("wheat", 10)]);
        novice.xp_centi = 0;
        assert_eq!(order(&novice, &c, chicken, Qty::One).blocked.as_deref(), Some("Ab Level 2"));
        let full = (0..c.mill_queue_size()).fold(stocked(&[("wheat", 100)]), |s, _| apply(&s, &c, 0, &Command::MillQueue { recipe: 1 }).unwrap().0);
        let o = order(&full, &c, chicken, Qty::Max);
        assert_eq!((o.count, o.blocked.as_deref()), (0, Some("Stapel voll")));
        assert_eq!(start_label(&o), "Stapel voll");
    }

    #[test]
    fn the_order_counts_ingredients_and_time() {
        let c = catalog();
        let chicken = c.feed_recipe(1).unwrap();
        let o = order(&stocked(&[("wheat", 7)]), &c, chicken, Qty::Five);
        assert_eq!((o.count, o.max, o.blocked.clone()), (3, 3, None));
        assert_eq!(o.total, vec![("wheat".to_string(), 6)]);
        assert_eq!(o.seconds, 360);
        assert_eq!(start_label(&o), "Stapel anwerfen · 3×");
        let note = order_note(&o, 5, |w| w.to_uppercase());
        assert_eq!(note, "braucht 6 WHEAT · dauert 6:00 · nur 3 möglich");
        let one = order(&stocked(&[("wheat", 7)]), &c, chicken, Qty::One);
        assert_eq!(order_note(&one, 1, str::to_string), "braucht 2 wheat · dauert 2:00");
    }

    #[test]
    fn a_blocked_order_still_tells_what_one_job_needs() {
        let c = catalog();
        let rabbit = c.feed_recipe(2).unwrap();
        assert_eq!(per_batch_note(rabbit, str::to_string), "je Auftrag: 2 carrot, 1 salad · dauert 2:30");
    }

    #[test]
    fn hover_texts_explain_slots_and_rows() {
        let name = |w: &str| w.to_uppercase();
        assert_eq!(slot_tip(&Slot::Running { feed: "cow".into(), left: 90, frac: 0.5 }, 0, name), vec!["COW-Futter läuft".to_string(), "fertig in 1:30 · läuft bis zum Ende".to_string()]);
        assert_eq!(slot_tip(&Slot::Waiting { feed: "cow".into(), done_in: 300 }, 2, name), vec!["COW-Futter · Platz 3".to_string(), "fertig in 5:00 · × gibt die Zutaten zurück".to_string()]);
        assert!(slot_tip(&Slot::Free, 4, name).is_empty());
        let c = catalog();
        let cow = c.feed_recipe(4).unwrap();
        assert_eq!(row_tip(cow, 3, 0, name)[1], "ab Level 8 · du bist Level 3");
        assert_eq!(row_tip(cow, 9, 2, name)[1], "noch 2× möglich (Lager und freie Plätze)");
        assert_eq!(row_tip(cow, 9, 0, name)[1], "Zutaten fehlen oder Stapel voll");
    }

    #[test]
    fn rule_errors_become_short_reasons() {
        assert_eq!(reason(&ActionError::QueueFull), "Stapel voll");
        assert_eq!(reason(&ActionError::NotEnoughIngredients), "Zutaten fehlen");
        assert_eq!(reason(&ActionError::LevelTooLow { required: 4, current: 2 }), "Ab Level 4");
        assert_eq!(reason(&ActionError::UnknownRecipe), "unbekanntes Rezept");
    }

    // ---------- Stapel ----------

    #[test]
    fn slots_show_running_waiting_and_free_places() {
        let c = catalog();
        let s = stocked(&[("wheat", 10), ("carrot", 2), ("salad", 1)]);
        let s = [1, 2, 1].iter().fold(s, |s, r| apply(&s, &c, 1_000, &Command::MillQueue { recipe: *r }).unwrap().0);
        let list = slots(&s, &c, 1_030);
        assert_eq!(list.len(), c.mill_queue_size());
        assert_eq!(list[0], Slot::Running { feed: "chicken".into(), left: 90, frac: 0.25 });
        assert_eq!(list[1], Slot::Waiting { feed: "rabbit".into(), done_in: 240 });
        assert_eq!(list[2], Slot::Waiting { feed: "chicken".into(), done_in: 360 });
        assert!(list[3..].iter().all(|s| *s == Slot::Free));
    }

    #[test]
    fn the_stack_title_counts_places_and_time() {
        assert_eq!(stack_title(3, 12, 750), "Stapel: 3/12 · fertig in 12:30");
        assert_eq!(stack_title(0, 12, 0), "Stapel: 0/12 · die Mühle steht still");
    }

    #[test]
    fn the_feed_bar_lists_every_feed_with_german_names() {
        let feed: BTreeMap<String, u32> = [("cow".to_string(), 2), ("chicken".to_string(), 4)].into();
        assert_eq!(feed_summary(&feed, |w| w.to_uppercase()), "Futter im Lager: CHICKEN 4 · COW 2");
        assert_eq!(feed_summary(&BTreeMap::new(), str::to_string), "Futter im Lager: noch keins");
    }

    #[test]
    fn the_banner_fires_only_when_the_last_job_finished() {
        let done = Event::MillFinished { feed: "chicken".into(), amount: 1 };
        assert!(stack_done(std::slice::from_ref(&done), true));
        assert!(!stack_done(std::slice::from_ref(&done), false), "es läuft noch etwas");
        assert!(!stack_done(&[Event::MillQueued { recipe: 1 }], true), "nichts fertig geworden");
    }
}
