//! Auftragsfenster: Waren mit Fortschrittsbalken und Anbau-Tipp, Belohnung, Liefern/Ablehnen und der Helfer-Schalter.

use crate::modal::{inside, Rect};

pub const CARD_W: f32 = 660.0;
const HEAD_H: f32 = 96.0;
pub const ROW_H: f32 = 72.0;
const FOOT_H: f32 = 150.0;
const BUTTON_H: f32 = 48.0;
const PAD: f32 = 24.0;
/// Platz über den Knöpfen für Belohnung und Helfer-Hinweis (siehe `draw_orders`).
#[cfg(test)]
const NOTE_H: f32 = 64.0;

pub struct Layout {
    pub card: Rect,
    /// Zeilen der Waren (leer, wenn kein Auftrag offen ist)
    pub rows: Vec<Rect>,
    pub deliver: Rect,
    pub decline: Rect,
    pub helper: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    Deliver,
    Decline,
    Helper,
    Card,
}

/// Höhe der Karte für `rows` Waren.
pub fn card_height(rows: usize) -> f32 {
    HEAD_H + rows.max(1) as f32 * ROW_H + FOOT_H
}

pub fn layout(card: Rect, rows: usize) -> Layout {
    let row_rects = (0..rows).map(|i| (card.0 + PAD, card.1 + HEAD_H + i as f32 * ROW_H, card.2 - 2.0 * PAD, ROW_H - 8.0)).collect();
    let buttons_y = card.1 + card.3 - PAD - BUTTON_H;
    let third = (card.2 - 2.0 * PAD - 2.0 * 12.0) / 3.0;
    let at = |i: f32| (card.0 + PAD + i * (third + 12.0), buttons_y, third, BUTTON_H);
    Layout { card, rows: row_rects, deliver: at(0.0), decline: at(1.0), helper: at(2.0) }
}

pub fn hit(l: &Layout, p: (f32, f32)) -> Option<Hit> {
    if inside(crate::modal::close_rect(l.card), p) {
        return Some(Hit::Close);
    }
    if inside(l.deliver, p) {
        return Some(Hit::Deliver);
    }
    if inside(l.decline, p) {
        return Some(Hit::Decline);
    }
    if inside(l.helper, p) {
        return Some(Hit::Helper);
    }
    inside(l.card, p).then_some(Hit::Card)
}

/// Anbau-Tipp zu einer Ware: wie lange es dauert und woher sie kommt, falls ein Item sie liefert.
pub fn grow_hint(catalog: &farm_core::Catalog, ware: &str) -> String {
    let source = catalog
        .items()
        .iter()
        .filter(|i| i.is_buyable && i.is_harvestable() && !i.id.ends_with("_1") && !i.id.ends_with("_2"))
        .filter(|i| i.revenue_item == ware || (i.revenue_item.is_empty() && i.id == ware))
        .min_by(|a, b| a.growth_secs.total_cmp(&b.growth_secs));
    match source {
        Some(i) => {
            let time = crate::shop::format_duration((i.growth_secs / 60.0).round() as u32);
            // Den Namen nur nennen, wenn die Ware anders heißt als das, was man anbaut
            if crate::names::display_name(&i.id) == crate::names::ware_name(ware) { format!("braucht {time}") } else { format!("{} · {time}", crate::names::display_name(&i.id)) }
        }
        None => "aus dem Stall / der Mühle".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modal::card_rect;

    #[test]
    fn the_card_grows_with_the_wares_and_buttons_stay_inside() {
        let (a, b) = (card_height(1), card_height(3));
        assert!(b > a);
        for screen in [(1000.0, 700.0), (1280.0, 800.0), (1400.0, 860.0), (1920.0, 1080.0)] {
            let card = card_rect(CARD_W, b, screen);
            let l = layout(card, 3);
            for r in [l.deliver, l.decline, l.helper] {
                assert!(r.0 >= card.0 && r.0 + r.2 <= card.0 + card.2 && r.1 + r.3 <= card.1 + card.3);
                assert!(r.3 >= 44.0 && r.2 >= 120.0, "klickbar groß genug");
            }
            assert!(l.deliver.0 + l.deliver.2 < l.decline.0 && l.decline.0 + l.decline.2 < l.helper.0, "Knöpfe überlappen nicht");
            let last = l.rows.last().unwrap();
            assert!(last.1 + last.3 < l.deliver.1 - NOTE_H, "{screen:?}: Zeilen enden über Belohnung und Hinweis");
        }
    }

    #[test]
    fn clicks_find_each_button() {
        let card = card_rect(CARD_W, card_height(2), (1400.0, 860.0));
        let l = layout(card, 2);
        let c = |r: Rect| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        assert_eq!(hit(&l, c(l.deliver)), Some(Hit::Deliver));
        assert_eq!(hit(&l, c(l.decline)), Some(Hit::Decline));
        assert_eq!(hit(&l, c(l.helper)), Some(Hit::Helper));
        assert_eq!(hit(&l, c(crate::modal::close_rect(card))), Some(Hit::Close));
        assert_eq!(hit(&l, (2.0, 2.0)), None);
    }

    #[test]
    fn the_grow_hint_gives_the_time_and_a_source_only_if_it_differs() {
        let c = farm_core::Catalog::embedded().unwrap();
        assert_eq!(grow_hint(&c, "wheat"), "braucht 10m", "der Name steht schon darüber");
        assert!(grow_hint(&c, "apple").starts_with("Apfelbaum"), "{}", grow_hint(&c, "apple"));
        assert_eq!(grow_hint(&c, "zzz_unbekannt"), "aus dem Stall / der Mühle");
    }
}
