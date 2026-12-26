//! Kartenraster der Seitenleiste: reine Anordnung (ohne Zeichnen), damit sie testbar bleibt.
//! Verfügbare Einträge stehen oben, gesperrte darunter unter einer eigenen Überschrift.

pub const GAP: f32 = 8.0;
pub const COLS: usize = 2;
pub const CARD_H: f32 = 112.0;
pub const HEADER_H: f32 = 30.0;

pub type Rect = (f32, f32, f32, f32);

#[derive(Debug, Clone, PartialEq)]
pub enum Slot {
    Header { y: f32, label: &'static str },
    Card { index: usize, rect: Rect },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub slots: Vec<Slot>,
    pub content_h: f32,
}

/// Ordnet die Einträge in `COLS` Spalten an. `locked[i]` = Eintrag ist noch gesperrt; die Reihenfolge der
/// Eingabe bleibt erhalten, gesperrte Einträge kommen (stabil) hinter die verfügbaren.
/// Koordinaten sind relativ zur linken oberen Ecke der Liste (ohne Scroll).
pub fn build(panel_w: f32, locked: &[bool]) -> Grid {
    build_with(panel_w, locked, COLS, CARD_H)
}

/// Wie `build`, aber mit eigener Spaltenzahl und Kartenhöhe (Mühle: eine Spalte, flache Zeilen).
pub fn build_with(panel_w: f32, locked: &[bool], cols: usize, card_h: f32) -> Grid {
    let cols = cols.max(1);
    let card_w = (panel_w - GAP * (cols as f32 + 1.0)) / cols as f32;
    let order: Vec<usize> = (0..locked.len()).filter(|&i| !locked[i]).chain((0..locked.len()).filter(|&i| locked[i])).collect();
    let free = locked.iter().filter(|l| !**l).count();
    let mut slots = Vec::with_capacity(order.len() + 2);
    let mut y = GAP;
    let mut column = 0;
    for (pos, &index) in order.iter().enumerate() {
        if pos == free && free < locked.len() {
            if column != 0 {
                column = 0;
                y += card_h + GAP;
            }
            slots.push(Slot::Header { y, label: "Noch gesperrt" });
            y += HEADER_H;
        }
        let x = GAP + column as f32 * (card_w + GAP);
        slots.push(Slot::Card { index, rect: (x, y, card_w, card_h) });
        column += 1;
        if column == cols {
            column = 0;
            y += card_h + GAP;
        }
    }
    if column != 0 {
        y += card_h + GAP;
    }
    Grid { slots, content_h: y }
}

/// Seitlicher Abstand der Reiterleiste zum Rand der Seitenleiste.
pub const TAB_INSET: f32 = GAP;

/// Reiterzellen (x, Breite) relativ zur Leiste: lückenlos zwischen den Rändern, jede Zelle so breit wie ihr
/// Text plus gleicher Zuschlag – der Text sitzt mittig, die Abstände zwischen den Texten sind gleich.
pub fn tab_cells(label_widths: &[f32], panel_w: f32) -> Vec<(f32, f32)> {
    let inner = panel_w - 2.0 * TAB_INSET;
    let slack = (inner - label_widths.iter().sum::<f32>()).max(0.0) / label_widths.len().max(1) as f32;
    label_widths
        .iter()
        .scan(TAB_INSET, |x, w| {
            let cell = (*x, w + slack);
            *x += w + slack;
            Some(cell)
        })
        .collect()
}

/// Welcher Reiter liegt an `x` (relativ zur Leiste)?
pub fn tab_at(cells: &[(f32, f32)], x: f32) -> Option<usize> {
    cells.iter().position(|(cx, cw)| x >= *cx && x < cx + cw)
}

fn inside(r: Rect, p: (f32, f32)) -> bool {
    p.0 >= r.0 && p.0 <= r.0 + r.2 && p.1 >= r.1 && p.1 <= r.1 + r.3
}

/// Welcher Eintrag liegt unter `p` (relativ zur Liste, Scroll schon eingerechnet)?
pub fn card_at(grid: &Grid, p: (f32, f32)) -> Option<usize> {
    grid.slots.iter().find_map(|s| match s {
        Slot::Card { index, rect } if inside(*rect, p) => Some(*index),
        _ => None,
    })
}

pub fn clamp_scroll(scroll: f32, content_h: f32, view_h: f32) -> f32 {
    scroll.clamp(0.0, (content_h - view_h).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 330.0;

    fn rects(g: &Grid) -> Vec<(usize, Rect)> {
        g.slots.iter().filter_map(|s| if let Slot::Card { index, rect } = s { Some((*index, *rect)) } else { None }).collect()
    }

    #[test]
    fn cards_fill_two_columns_inside_the_panel() {
        let g = build(W, &[false; 5]);
        let cards = rects(&g);
        assert_eq!(cards.len(), 5);
        for (_, r) in &cards {
            assert!(r.0 >= GAP && r.0 + r.2 <= W - GAP + 0.01, "innerhalb der Leiste: {r:?}");
        }
        assert_eq!(cards[0].1 .1, cards[1].1 .1, "gleiche Zeile");
        assert!(cards[2].1 .1 > cards[0].1 .1, "dritte Karte in der nächsten Zeile");
        assert!(g.content_h >= cards[4].1 .1 + CARD_H);
    }

    #[test]
    fn one_column_rows_fill_the_panel_width_and_stack() {
        let g = build_with(W, &[false; 3], 1, 80.0);
        let cards = rects(&g);
        assert_eq!(cards.len(), 3);
        for (_, r) in &cards {
            assert!((r.0 - GAP).abs() < 0.01 && (r.2 - (W - 2.0 * GAP)).abs() < 0.01 && r.3 == 80.0, "{r:?}");
        }
        assert!(cards[1].1 .1 >= cards[0].1 .1 + 80.0 + GAP - 0.01);
        assert!(g.content_h >= cards[2].1 .1 + 80.0);
    }

    #[test]
    fn locked_cards_come_last_under_their_own_header() {
        let g = build(W, &[false, true, false, true]);
        let order: Vec<usize> = rects(&g).iter().map(|(i, _)| *i).collect();
        assert_eq!(order, [0, 2, 1, 3]);
        let header = g.slots.iter().position(|s| matches!(s, Slot::Header { .. })).unwrap();
        let first_locked = g.slots.iter().position(|s| matches!(s, Slot::Card { index: 1, .. })).unwrap();
        assert_eq!(first_locked, header + 1, "Überschrift direkt vor den gesperrten Karten");
    }

    #[test]
    fn there_is_no_header_when_nothing_is_locked_or_everything_is() {
        assert!(!build(W, &[false, false]).slots.iter().any(|s| matches!(s, Slot::Header { .. })));
        let all = build(W, &[true, true]);
        assert!(matches!(all.slots[0], Slot::Header { .. }), "alles gesperrt: Überschrift oben");
    }

    #[test]
    fn a_header_after_an_odd_number_of_cards_starts_a_new_row() {
        let g = build(W, &[false, false, false, true]);
        let (Some(Slot::Header { y, .. }), Some((_, last))) = (g.slots.iter().find(|s| matches!(s, Slot::Header { .. })), rects(&g).last().copied()) else { panic!() };
        let third = rects(&g).iter().find(|(i, _)| *i == 2).unwrap().1;
        assert!(*y >= third.1 + CARD_H, "Überschrift unter der halbvollen Zeile");
        assert!(last.1 >= *y + HEADER_H);
    }

    #[test]
    fn clicks_find_the_card_and_misses_find_nothing() {
        let g = build(W, &[false, false, false]);
        let cards = rects(&g);
        let centre = |r: Rect| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        assert_eq!(card_at(&g, centre(cards[1].1)), Some(1));
        assert_eq!(card_at(&g, centre(cards[2].1)), Some(2));
        assert_eq!(card_at(&g, (1.0, 1.0)), None, "Rand");
        assert_eq!(card_at(&g, (W / 2.0, g.content_h + 50.0)), None);
    }

    #[test]
    fn tabs_fill_the_header_with_equal_gaps_between_the_labels() {
        let labels = [32.0, 46.0, 38.0, 36.0, 44.0, 42.0];
        let cells = tab_cells(&labels, W);
        assert_eq!(cells.len(), labels.len());
        assert!((cells[0].0 - TAB_INSET).abs() < 0.01, "Abstand zum linken Rand");
        let (lx, lw) = cells[5];
        assert!((lx + lw - (W - TAB_INSET)).abs() < 0.01, "„Markt“ hält Abstand zum rechten Rand");
        for pair in cells.windows(2) {
            assert!((pair[0].0 + pair[0].1 - pair[1].0).abs() < 0.01, "lückenlos klickbar");
        }
        // Text mittig in der Zelle: Abstand zwischen den Texten überall gleich
        let gaps: Vec<f32> = (0..5).map(|i| {
            let right_of_text = cells[i].0 + (cells[i].1 + labels[i]) / 2.0;
            let left_of_next = cells[i + 1].0 + (cells[i + 1].1 - labels[i + 1]) / 2.0;
            left_of_next - right_of_text
        }).collect();
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 0.01 && *g > 0.0), "{gaps:?}");
    }

    #[test]
    fn tab_clicks_hit_the_cell_under_the_pointer() {
        let cells = tab_cells(&[0.0; 6], W);
        assert_eq!(tab_at(&cells, TAB_INSET + 1.0), Some(0));
        assert_eq!(tab_at(&cells, W - TAB_INSET - 1.0), Some(5));
        assert_eq!(tab_at(&cells, 2.0), None, "Rand neben den Reitern");
        assert!((cells[0].1 - cells[5].1).abs() < 0.01, "ohne Textbreiten gleich breit");
    }

    #[test]
    fn scroll_is_clamped_to_the_content() {
        assert_eq!(clamp_scroll(-10.0, 1000.0, 400.0), 0.0);
        assert_eq!(clamp_scroll(900.0, 1000.0, 400.0), 600.0);
        assert_eq!(clamp_scroll(50.0, 300.0, 400.0), 0.0, "kurzer Inhalt: nie scrollen");
    }
}
