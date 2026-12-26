//! Anordnung der Gartenleiste (reine Logik): Werkzeug- und Drehknöpfe rechtsbündig, Gartenknöpfe links.
//! Wird es eng, verlieren die rechten Knöpfe ihre Tastenhinweise und die Gartenknöpfe bekommen kurze
//! Beschriftungen; was dann noch nicht passt, entfällt – nichts überlappt und nichts ragt über die Seitenleiste.

use crate::hud::fit_count;
use crate::ui::{S16, S8};

/// Abstand zwischen Knöpfen und zum Rand.
pub const GAP: f32 = S8;
/// Mindestabstand zwischen linker und rechter Gruppe.
pub const SPLIT: f32 = S16;

/// Geschätzte Knopfbreite (16 px fett ≈ 9 px je Zeichen) plus Innenabstand; gilt für Zeichnen und Klick.
pub fn button_w(label: &str) -> f32 {
    20.0 + 9.0 * label.chars().count() as f32
}

/// Breite eines Knopfs mit Tastenhinweis hinter der Beschriftung.
pub fn keyed_w(label: &str, key: &str) -> f32 {
    button_w(label) + S8 + 9.0 * key.chars().count() as f32
}

/// (x, Breite) je Knopf.
pub type Span = (f32, f32);

#[derive(Debug, Clone, PartialEq)]
pub struct BarLayout {
    pub left: Vec<Span>,
    pub right: Vec<Span>,
    /// Kurze Beschriftungen für die linke Gruppe verwenden.
    pub compact: bool,
    /// Rechte Gruppe ohne Tastenhinweise (schmales Fenster).
    pub compact_right: bool,
}

fn total(widths: &[f32]) -> f32 {
    widths.iter().sum::<f32>() + GAP * widths.len().saturating_sub(1) as f32
}

/// Ordnet die Leiste der Breite `width` an. `left_full`/`left_short` sind die Breiten der Gartenknöpfe mit
/// langer bzw. kurzer Beschriftung, `right_full`/`right_short` die der rechtsbündigen Knöpfe mit bzw. ohne
/// Tastenhinweis (in Lesereihenfolge). Die kurze rechte Form gilt, sobald sonst kein Gartenknopf mehr passt.
pub fn layout(left_full: &[f32], left_short: &[f32], right_full: &[f32], right_short: &[f32], width: f32) -> BarLayout {
    let min_left = left_short.first().copied().unwrap_or(0.0);
    let compact_right = width - GAP - total(right_full) - SPLIT - GAP < min_left;
    let right = if compact_right { right_short } else { right_full };
    let right_start = width - GAP - total(right);
    let right_spans = place(right, right_start);
    let room = (right_start - SPLIT - GAP).max(0.0);
    let full_fits = fit_count(left_full, GAP, room) == left_full.len();
    let (widths, compact) = if full_fits { (left_full, false) } else { (left_short, true) };
    let shown = fit_count(widths, GAP, room);
    BarLayout { left: place(&widths[..shown], GAP), right: right_spans, compact, compact_right }
}

fn place(widths: &[f32], start: f32) -> Vec<Span> {
    widths
        .iter()
        .scan(start, |x, w| {
            let span = (*x, *w);
            *x += w + GAP;
            Some(span)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL_W: f32 = 330.0;

    const TOOLS: [(&str, Option<&str>); 7] =
        [("Zucht", Some("B")), ("Mühle", Some("M")), ("Aufträge •", Some("O")), ("Statistik", Some("I")), ("Helfer AN", Some("J")), ("< Q", None), ("E >", None)];

    fn tools() -> Vec<f32> {
        TOOLS.iter().map(|(l, k)| k.map_or_else(|| button_w(l), |k| keyed_w(l, k))).collect()
    }

    /// Ohne Tastenhinweis (schmale Fenster).
    fn tools_short() -> Vec<f32> {
        TOOLS.iter().map(|(l, _)| button_w(l)).collect()
    }

    fn gardens(n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut full: Vec<f32> = (1..=n).map(|i| button_w(&format!("Garten {i}"))).collect();
        let mut short: Vec<f32> = (1..=n).map(|i| button_w(&i.to_string())).collect();
        full.push(button_w("+ Garten 5 (8.000,00)"));
        short.push(button_w("+"));
        (full, short)
    }

    fn no_overlap(l: &BarLayout, width: f32) {
        let all: Vec<Span> = l.left.iter().chain(&l.right).copied().collect();
        for pair in all.windows(2) {
            assert!(pair[0].0 + pair[0].1 + GAP <= pair[1].0 + 0.01, "überlappt: {pair:?}");
        }
        if let (Some(last_left), Some(first_right)) = (l.left.last(), l.right.first()) {
            assert!(last_left.0 + last_left.1 + SPLIT <= first_right.0 + 0.01);
        }
        let end = l.right.last().map_or(0.0, |r| r.0 + r.1);
        assert!(end <= width - GAP + 0.01, "ragt über die Seitenleiste");
    }

    #[test]
    fn right_group_ends_flush_at_the_panel_edge() {
        for screen in [1000.0, 1280.0, 1400.0, 1920.0] {
            let width = screen - PANEL_W;
            let (full, short) = gardens(1);
            let l = layout(&full, &short, &tools(), &tools_short(), width);
            let last = l.right.last().unwrap();
            assert!((last.0 + last.1 - (width - GAP)).abs() < 0.01, "{screen}");
            no_overlap(&l, width);
        }
    }

    #[test]
    fn narrow_bars_drop_the_key_hints_on_the_right_instead_of_leaving_the_window() {
        let (full, short) = gardens(1);
        let l = layout(&full, &short, &tools(), &tools_short(), 1000.0 - PANEL_W);
        assert!(l.compact_right, "1000 px: Tastenhinweise entfallen");
        assert!(l.right[0].0 >= GAP && !l.left.is_empty(), "nichts links aus dem Bild, der erste Garten bleibt");
        no_overlap(&l, 1000.0 - PANEL_W);
        let wide = layout(&full, &short, &tools(), &tools_short(), 1400.0 - PANEL_W);
        assert!(!wide.compact_right, "1400 px: Tastenhinweise bleiben");
    }

    #[test]
    fn wide_bars_keep_the_long_labels() {
        let (full, short) = gardens(1);
        let l = layout(&full, &short, &tools(), &tools_short(), 1400.0 - PANEL_W);
        assert!(!l.compact);
        assert_eq!(l.left.len(), 2, "Garten und Kaufknopf");
    }

    #[test]
    fn narrow_bars_switch_to_short_labels_instead_of_overlapping() {
        for screen in [1000.0, 1280.0] {
            let (full, short) = gardens(4);
            let l = layout(&full, &short, &tools(), &tools_short(), screen - PANEL_W);
            assert!(l.compact, "{screen}");
            assert!(!l.left.is_empty(), "{screen}: mindestens der erste Garten bleibt");
            no_overlap(&l, screen - PANEL_W);
        }
    }

    #[test]
    fn too_many_gardens_are_cut_off_rather_than_drawn_under_the_tools() {
        let (full, short) = gardens(15);
        let l = layout(&full, &short, &tools(), &tools_short(), 1000.0 - PANEL_W);
        assert!(l.left.len() < full.len());
        no_overlap(&l, 1000.0 - PANEL_W);
    }

    #[test]
    fn buttons_are_spaced_evenly() {
        let l = layout(&[50.0, 60.0], &[20.0, 20.0], &[40.0, 40.0], &[30.0, 30.0], 1000.0);
        assert_eq!(l.left, [(GAP, 50.0), (GAP + 50.0 + GAP, 60.0)]);
        assert_eq!(l.right, [(1000.0 - GAP - 88.0, 40.0), (1000.0 - GAP - 40.0, 40.0)]);
    }
}
