//! Kopfleiste, Fußzeile und Hinweise im Spiel: Münzen, Level mit XP-Fortschritt, Status-Chips, Tastenhilfe.
//! Gestaltung wie das Menü (`ui`): warme Neutrale, Waldgrün, Bernstein nur für Auswahl und Münzen.

use macroquad::prelude::*;

use crate::ui::{self, color, rgba, S16, S24, S8};

pub const HUD_H: f32 = 68.0;
pub const FOOTER_H: f32 = 40.0;
const CHIP_H: f32 = 40.0;
const CHIP_GAP: f32 = 8.0;
const XP_BAR: (f32, f32) = (220.0, 6.0);
/// Schiene des XP-Balkens: hell genug, dass man sieht, wie viel noch fehlt.
const XP_TRACK: ui::Rgb = (0.30, 0.27, 0.23);
const STOCK_LIST_MAX: usize = 14;
const _: () = assert!(HUD_H >= 56.0 && FOOTER_H >= 36.0 && CHIP_H >= 36.0 && CHIP_H < HUD_H, "Leisten brauchen klickbare Proportionen");

pub struct Chip {
    pub label: String,
    pub value: String,
    pub warn: bool,
    /// Kleiner = wichtiger; bei Platzmangel fallen die unwichtigsten Chips zuerst weg.
    pub priority: u8,
}

pub struct HudModel {
    pub coins: String,
    pub level: u32,
    pub xp_frac: f32,
    pub xp_text: String,
    pub chips: Vec<Chip>,
    /// Lager (Name, Menge) für die Aufklappliste unter dem Lager-Chip
    pub stock: Vec<(String, u32)>,
}

#[derive(Clone, Copy)]
pub struct Fonts<'a> {
    pub body: Option<&'a Font>,
    pub bold: Option<&'a Font>,
}

/// Ganze Zahl mit Tausenderpunkten: 826214312 → „826.214.312“.
pub fn format_int(n: u64) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    grouped
}

/// 137877377 Cent → „1.378.773,77“ (deutsche Schreibweise).
pub fn format_money(centi: u64) -> String {
    format!("{},{:02}", format_int(centi / 100), centi % 100)
}

/// Wie viele Elemente (Breiten in Pixeln) passen mit Abstand in `available`?
pub fn fit_count(widths: &[f32], gap: f32, available: f32) -> usize {
    let mut used = 0.0;
    for (i, w) in widths.iter().enumerate() {
        let next = used + if i == 0 { 0.0 } else { gap } + w;
        if next > available {
            return i;
        }
        used = next;
    }
    widths.len()
}

/// Welche Chips passen in `available`? Wichtigste zuerst (Priorität aufsteigend), Ergebnis in Lesereihenfolge.
pub fn pick_chips(widths: &[f32], priority: &[u8], gap: f32, available: f32) -> Vec<usize> {
    let mut by_rank: Vec<usize> = (0..widths.len()).collect();
    by_rank.sort_by_key(|&i| (priority[i], i));
    let mut picked: Vec<usize> = Vec::new();
    let mut used = 0.0;
    for i in by_rank {
        let next = used + widths[i] + if picked.is_empty() { 0.0 } else { gap };
        if next <= available {
            used = next;
            picked.push(i);
        }
    }
    picked.sort_unstable();
    picked
}

/// Linke Kanten rechtsbündig gesetzter Chips, die bei `right` enden.
pub fn chip_xs(widths: &[f32], gap: f32, right: f32) -> Vec<f32> {
    let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    widths
        .iter()
        .scan(right - total, |x, w| {
            let left = *x;
            *x += w + gap;
            Some(left)
        })
        .collect()
}

fn text(s: &str, x: f32, y: f32, size: f32, color: Color, font: Option<&Font>) {
    draw_text_ex(s, x, y, TextParams { font, font_size: size as u16, color, ..Default::default() });
}

fn width(s: &str, size: f32, font: Option<&Font>) -> f32 {
    measure_text(s, font, size as u16, 1.0).width
}

pub fn draw_top(model: &HudModel, fonts: Fonts, mouse: (f32, f32)) {
    let w = screen_width();
    // Kopfzeile mit Tiefe: leichter Verlauf nach unten und eine warme Lichtkante oben
    ui::vgradient(0.0, 0.0, w, HUD_H, color::SURFACE_HI, (0.075, 0.065, 0.05));
    draw_rectangle(0.0, 0.0, w, 1.0, rgba(color::ACCENT, 0.14));
    draw_rectangle(0.0, 0.5, w, 1.0, rgba(color::TEXT, 0.05));
    draw_rectangle(0.0, HUD_H - 1.0, w, 1.0, rgba(color::BORDER, 0.7));

    // Level-Plakette
    let (cx, cy) = (S16 + 22.0, HUD_H / 2.0);
    draw_circle(cx, cy, 25.0, rgba(color::ACCENT, 0.16)); // weicher Hof
    draw_circle(cx, cy, 22.0, rgba(color::ACCENT, 1.0));
    draw_circle(cx, cy, 19.5, rgba(color::BRAND, 1.0));
    draw_circle(cx - 6.0, cy - 7.0, 9.0, rgba((0.42, 0.72, 0.48), 0.55)); // Licht von links oben
    let level = model.level.to_string();
    let size = if level.len() > 2 { 18.0 } else { 22.0 };
    text(&level, cx - width(&level, size, fonts.bold) / 2.0, cy + size * 0.33, size, rgba(color::ON_BRAND, 1.0), fonts.bold);

    // Münzen und XP
    let x0 = cx + 22.0 + S16;
    draw_circle(x0 + 8.0, 24.0, 9.0, rgba((0.0, 0.0, 0.0), 0.25)); // Münze hebt sich ab
    draw_circle(x0 + 8.0, 23.0, 8.0, rgba(color::ACCENT, 1.0));
    draw_circle(x0 + 8.0, 23.0, 5.0, rgba((0.78, 0.55, 0.16), 1.0));
    draw_circle(x0 + 6.0, 21.0, 2.0, rgba((1.0, 0.92, 0.6), 0.9));
    text(&model.coins, x0 + 24.0, 30.0, 24.0, rgba(color::TEXT, 1.0), fonts.bold);
    let (bw, bh) = XP_BAR;
    let yb = 44.0;
    ui::pill(x0, yb, bw, bh, rgba(XP_TRACK, 1.0));
    if model.xp_frac > 0.0 {
        let filled = (bw * model.xp_frac.clamp(0.0, 1.0)).max(bh);
        ui::pill(x0, yb, filled, bh, rgba((0.55, 0.38, 0.10), 1.0));
        ui::pill(x0 + 1.0, yb + 1.5, (filled - 2.0).max(bh), bh * 0.55, rgba(color::ACCENT, 1.0)); // heller oben
        ui::shine(x0 + 1.0, yb + 0.5, (filled - 2.0).max(0.0), bh - 1.0, 3.2, 0.22); // Licht wandert entlang
        draw_circle(x0 + filled, yb + bh / 2.0, bh * 0.62, rgba(color::ACCENT, 0.35)); // Spitze glüht
    }
    text(&model.xp_text, x0 + bw + S8, 52.0, 14.0, rgba(color::MUTED, 1.0), fonts.body);

    // Status-Chips rechtsbündig; was nicht neben den XP-Block passt, entfällt nach Wichtigkeit
    let chips_x = x0 + bw + S8 + width(&model.xp_text, 14.0, fonts.body) + S24;
    let sizes: Vec<f32> = model.chips.iter().map(|c| chip_width(c, fonts)).collect();
    let priority: Vec<u8> = model.chips.iter().map(|c| c.priority).collect();
    let picked = pick_chips(&sizes, &priority, CHIP_GAP, (w - chips_x - S16).max(0.0));
    let picked_w: Vec<f32> = picked.iter().map(|&i| sizes[i]).collect();
    let y = (HUD_H - CHIP_H) / 2.0;
    for ((&i, x), cw) in picked.iter().zip(chip_xs(&picked_w, CHIP_GAP, w - S16)).zip(&picked_w) {
        let chip = &model.chips[i];
        let hovered = mouse.0 >= x && mouse.0 <= x + cw && mouse.1 >= y && mouse.1 <= y + CHIP_H;
        let is_stock = chip.label == "Lager";
        let fill = if hovered && is_stock { color::HOVER } else { color::SURFACE_HI };
        ui::pill(x, y, *cw, CHIP_H, rgba(fill, 1.0));
        let accent = if chip.warn { color::DANGER } else { color::MUTED };
        text(&chip.label, x + S16, y + 16.0, 13.0, rgba(accent, 1.0), fonts.body);
        text(&chip.value, x + S16, y + 33.0, 16.0, rgba(color::TEXT, 1.0), fonts.bold);
        if hovered && is_stock {
            draw_stock_list(model, x, y + CHIP_H + S8, fonts);
        }
    }
}

fn chip_width(chip: &Chip, fonts: Fonts) -> f32 {
    width(&chip.label, 13.0, fonts.body).max(width(&chip.value, 16.0, fonts.bold)) + 2.0 * S16
}

fn draw_stock_list(model: &HudModel, x: f32, y: f32, fonts: Fonts) {
    if model.stock.is_empty() {
        return;
    }
    let rows = model.stock.len().min(STOCK_LIST_MAX);
    let row_h = 24.0;
    let panel_w = 260.0;
    let h = rows as f32 * row_h + S16 + if model.stock.len() > rows { row_h } else { 0.0 };
    let x = x.min(screen_width() - panel_w - S8);
    ui::rounded(x, y, panel_w, h, 12.0, rgba(color::SURFACE, 0.98));
    for (i, (name, amount)) in model.stock.iter().take(rows).enumerate() {
        let ty = y + S8 + 17.0 + i as f32 * row_h;
        text(name, x + S16, ty, 16.0, rgba(color::TEXT, 1.0), fonts.body);
        let a = amount.to_string();
        text(&a, x + panel_w - S16 - width(&a, 16.0, fonts.bold), ty, 16.0, rgba(color::ACCENT, 1.0), fonts.bold);
    }
    if model.stock.len() > rows {
        text(&format!("… und {} weitere", model.stock.len() - rows), x + S16, y + S8 + 17.0 + rows as f32 * row_h, 14.0, rgba(color::MUTED, 1.0), fonts.body);
    }
}

/// Tastenhilfe in Wichtigkeitsfolge: bei schmalem Fenster entfallen die hinteren Einträge.
/// Zucht (B), Aufträge (O), Statistik (I), Helfer (J) und Drehen (Q/E) zeigt die Gartenleiste.
pub const KEYS: [(&str, &str); 13] = [
    ("Klick", "Pflanzen"),
    ("H", "Ernten"),
    ("V", "Säen"),
    ("S", "Verkaufen"),
    ("M", "Mühle"),
    ("U", "Upgrade"),
    ("C", "Ausmisten"),
    ("F", "Düngen"),
    ("G", "Gießen"),
    ("X", "Weg"),
    ("R", "Ansicht"),
    ("F3", "Tag/Nacht"),
    ("Rechts ziehen", "Karte"),
];

const KEY_SIZE: f32 = 13.0;
const LABEL_SIZE: f32 = 14.0;
/// Innenabstand der Tastenkappe links und rechts.
const KEY_PAD: f32 = S8;
/// Abstand Tastenkappe – Beschriftung.
const KEY_LABEL_GAP: f32 = 6.0;
const FOOTER_GAP: f32 = S16;

fn entry_w(key_w: f32, label_w: f32) -> f32 {
    key_w + 2.0 * KEY_PAD + KEY_LABEL_GAP + label_w
}

/// Lage der Einträge bei gegebenen Breiten: (x, Breite, Index); was nicht passt, entfällt (von hinten).
fn footer_spans(sizes: &[f32], available: f32) -> Vec<(f32, f32, usize)> {
    let shown = fit_count(sizes, FOOTER_GAP, available - 2.0 * S16);
    sizes
        .iter()
        .take(shown)
        .enumerate()
        .scan(S16, |x, (i, w)| {
            let span = (*x, *w, i);
            *x += w + FOOTER_GAP;
            Some(span)
        })
        .collect()
}

/// Lage der Einträge der Fußzeile: (x, Breite, Index in `KEYS`); was nicht passt, entfällt.
pub fn footer_layout(fonts: Fonts, available: f32) -> Vec<(f32, f32, usize)> {
    let sizes: Vec<f32> = KEYS.iter().map(|(k, l)| entry_w(width(k, KEY_SIZE, fonts.bold), width(l, LABEL_SIZE, fonts.body))).collect();
    footer_spans(&sizes, available)
}

/// Welcher Eintrag der Fußzeile liegt unter dem Zeiger?
pub fn footer_hit(fonts: Fonts, available: f32, p: (f32, f32)) -> Option<usize> {
    let top = screen_height() - FOOTER_H;
    if p.1 < top || p.1 > screen_height() {
        return None;
    }
    footer_layout(fonts, available).into_iter().find(|(x, w, _)| p.0 >= *x - S8 / 2.0 && p.0 <= x + w + S8 / 2.0).map(|(_, _, i)| i)
}

/// Fußzeile mit Tastenhilfe; jeder Eintrag ist ein Knopf. `active` hebt den gewählten Werkzeug-Eintrag hervor.
pub fn draw_footer(fonts: Fonts, available: f32, active: Option<&str>, mouse: (f32, f32)) {
    let top = screen_height() - FOOTER_H;
    ui::vgradient(0.0, top, screen_width(), FOOTER_H, color::SURFACE, (0.075, 0.065, 0.05));
    draw_rectangle(0.0, top, screen_width(), 1.0, rgba(color::BORDER, 0.7));
    let hovered = footer_hit(fonts, available, mouse);
    for (x, sz, i) in footer_layout(fonts, available) {
        let (key, label) = KEYS[i];
        let kw = width(key, KEY_SIZE, fonts.bold) + 2.0 * KEY_PAD;
        let on = active == Some(key);
        let hot = hovered == Some(i);
        if on || hot {
            ui::rounded(x - 6.0, top + 4.0, sz + 12.0, FOOTER_H - 8.0, 8.0, rgba(if on { color::BRAND } else { color::SURFACE_HI }, 1.0));
        }
        let cap = if on || hot { color::BG } else { color::SURFACE_HI };
        ui::rounded(x, top + 9.0, kw, 22.0, 6.0, rgba(cap, 1.0));
        text(key, x + KEY_PAD, top + 25.0, KEY_SIZE, rgba(color::ACCENT, 1.0), fonts.bold);
        let fg = if on || hot { color::TEXT } else { color::MUTED };
        text(label, x + kw + KEY_LABEL_GAP, top + 25.0, LABEL_SIZE, rgba(fg, 1.0), fonts.body);
    }
}

/// Hinweis als Pille über der Fußzeile, mittig im Spielfeld.
pub fn draw_toast(msg: &str, center_x: f32, fonts: Fonts) {
    // Lange Meldungen werden kleiner bzw. gekürzt, statt über die Seitenleiste zu ragen
    let max_text = (2.0 * center_x - 2.0 * S16 - 2.0 * S24).max(0.0);
    let (msg, size) = crate::shop::fit_text(msg, max_text, &[18.0, 15.0], |t, s| width(t, s, fonts.bold));
    let msg = msg.as_str();
    let w = width(msg, size, fonts.bold) + 2.0 * S24;
    let (x, y) = (center_x - w / 2.0, screen_height() - FOOTER_H - 52.0);
    ui::pill(x, y, w, 36.0, rgba(color::SURFACE, 0.96));
    text(msg, x + S24, y + 24.0, size, rgba(color::TEXT, 1.0), fonts.bold);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BarState {
    Active,
    Normal,
    Buy,
}

/// Pille in der Gartenleiste (Garten wechseln, kaufen, drehen).
pub fn draw_bar_button(rect: (f32, f32, f32, f32), label: &str, state: BarState, hovered: bool, fonts: Fonts) {
    draw_bar_button_keyed(rect, label, None, state, hovered, fonts);
}

/// Wie `draw_bar_button`, optional mit Tastenkürzel klein hinter der Beschriftung.
pub fn draw_bar_button_keyed(rect: (f32, f32, f32, f32), label: &str, key: Option<&str>, state: BarState, hovered: bool, fonts: Fonts) {
    let (x, y, w, h) = rect;
    let bg = match (state, hovered) {
        (BarState::Active, _) => color::BRAND,
        (_, true) => color::HOVER,
        _ => color::SURFACE_HI,
    };
    ui::pill(x, y, w, h, rgba(bg, 1.0));
    let fg = match state {
        BarState::Active => color::ON_BRAND,
        BarState::Buy => color::ACCENT,
        BarState::Normal => color::TEXT,
    };
    let size = 16.0;
    let (key_size, key_gap) = (13.0, 6.0);
    let key_w = key.map_or(0.0, |k| key_gap + width(k, key_size, fonts.bold));
    let lx = x + (w - width(label, size, fonts.bold) - key_w) / 2.0;
    let baseline = y + h / 2.0 + 5.0;
    text(label, lx, baseline, size, rgba(fg, 1.0), fonts.bold);
    if let Some(k) = key {
        let kc = if state == BarState::Active { color::ON_BRAND } else { color::ACCENT };
        text(k, x + (w + width(label, size, fonts.bold) - key_w) / 2.0 + key_gap, baseline - 1.0, key_size, rgba(kc, 0.85), fonts.bold);
    }
}

const TAB_SIZE: f32 = 15.0;

/// Textbreite einer Reiterbeschriftung (für `shop_grid::tab_cells`).
pub fn tab_label_w(label: &str, fonts: Fonts) -> f32 {
    width(label, TAB_SIZE, fonts.bold)
}

#[derive(Clone, Copy)]
pub struct TabLook {
    pub active: bool,
    pub hovered: bool,
}

/// Reiter der Seitenleiste: aktiver Reiter hell auf Fläche mit Bernstein-Unterstrich in Textbreite,
/// Hover hellt den Text auf.
pub fn draw_tab(rect: (f32, f32, f32, f32), label: &str, look: TabLook, fonts: Fonts) {
    let (x, y, w, h) = rect;
    let tw = tab_label_w(label, fonts);
    let tx = x + (w - tw) / 2.0;
    if look.active || look.hovered {
        let pad = 6.0;
        let fill = if look.active { color::SURFACE_HI } else { ui::mix(color::SURFACE, color::SURFACE_HI, 0.6) };
        ui::rounded(tx - pad, y + 4.0, tw + 2.0 * pad, h - 8.0, 6.0, rgba(fill, 1.0));
    }
    let fg = if look.active || look.hovered { color::TEXT } else { color::MUTED };
    text(label, tx, y + h / 2.0 + 5.0, TAB_SIZE, rgba(fg, 1.0), fonts.bold);
    if look.active {
        draw_rectangle(tx, y + h - 3.0, tw, 3.0, rgba(color::ACCENT, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_is_grouped_the_german_way() {
        assert_eq!(format_money(0), "0,00");
        assert_eq!(format_money(5), "0,05");
        assert_eq!(format_money(5700), "57,00");
        assert_eq!(format_money(137_877_377_43), "137.877.377,43");
        assert_eq!(format_money(100_000_00), "100.000,00");
        assert_eq!(format_int(826_214_312), "826.214.312");
        assert_eq!(format_int(999), "999");
    }

    #[test]
    fn only_as_many_chips_as_fit_are_shown() {
        assert_eq!(fit_count(&[100.0, 100.0, 100.0], 10.0, 320.0), 3);
        assert_eq!(fit_count(&[100.0, 100.0, 100.0], 10.0, 219.0), 2);
        assert_eq!(fit_count(&[100.0, 100.0, 100.0], 10.0, 209.0), 1);
        assert_eq!(fit_count(&[100.0, 100.0], 10.0, 50.0), 0);
        assert_eq!(fit_count(&[], 10.0, 50.0), 0);
    }

    #[test]
    fn chips_that_do_not_fit_are_dropped_by_priority_but_keep_their_order() {
        let widths = [100.0, 100.0, 100.0, 100.0];
        assert_eq!(pick_chips(&widths, &[0, 1, 2, 3], 10.0, 430.0), [0, 1, 2, 3]);
        assert_eq!(pick_chips(&widths, &[0, 3, 1, 2], 10.0, 320.0), [0, 2, 3], "Chip 1 ist am unwichtigsten");
        assert_eq!(pick_chips(&widths, &[3, 0, 1, 2], 10.0, 100.0), [1]);
        assert!(pick_chips(&widths, &[0, 1, 2, 3], 10.0, 50.0).is_empty());
        // ein breiter unwichtiger Chip verdrängt keine schmalen wichtigen
        assert_eq!(pick_chips(&[100.0, 300.0, 50.0], &[0, 2, 1], 10.0, 200.0), [0, 2]);
    }

    #[test]
    fn chips_sit_flush_right_with_even_gaps() {
        let xs = chip_xs(&[100.0, 50.0], 10.0, 1000.0);
        assert_eq!(xs, [840.0, 950.0]);
    }

    /// Grobe Textbreite ohne Schrift (etwas großzügiger als die Systemschrift).
    fn est(s: &str, size: f32) -> f32 {
        s.chars().count() as f32 * size * 0.55
    }

    fn est_sizes() -> Vec<f32> {
        KEYS.iter().map(|(k, l)| entry_w(est(k, KEY_SIZE), est(l, LABEL_SIZE))).collect()
    }

    #[test]
    fn footer_entries_never_overlap_and_stay_inside() {
        for available in [1000.0, 1280.0, 1400.0, 1920.0] {
            let spans = footer_spans(&est_sizes(), available);
            assert!(!spans.is_empty());
            for pair in spans.windows(2) {
                assert!(pair[0].0 + pair[0].1 + FOOTER_GAP <= pair[1].0 + 0.01, "{available}: {pair:?}");
            }
            let (x, w, _) = spans.last().copied().unwrap();
            assert!(x + w <= available - S16 + 0.01, "{available}: ragt über den Rand");
            let order: Vec<usize> = spans.iter().map(|s| s.2).collect();
            assert_eq!(order, (0..spans.len()).collect::<Vec<_>>(), "gekürzt wird von hinten (unwichtigste zuerst)");
        }
    }

    #[test]
    fn the_whole_key_help_fits_at_1400_px() {
        assert_eq!(footer_spans(&est_sizes(), 1400.0).len(), KEYS.len());
        assert!(footer_spans(&est_sizes(), 1000.0).len() < KEYS.len(), "schmal: gekürzt statt gequetscht");
    }

    #[test]
    fn the_mill_window_has_a_footer_entry() {
        assert!(KEYS.contains(&("M", "Mühle")), "M öffnet das Mühlen-Fenster auch aus der Fußzeile");
    }

    #[test]
    fn footer_does_not_repeat_the_bar_buttons() {
        for key in ["B", "O", "I", "J", "Q E"] {
            assert!(KEYS.iter().all(|(k, _)| *k != key), "{key} steht schon in der Gartenleiste");
        }
    }
}
