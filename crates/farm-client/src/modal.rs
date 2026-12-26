//! Gemeinsamer Rahmen der großen Fenster (Zucht, Mühle, Aufträge, Statistik): abgedunkelter Hintergrund,
//! Karte in der Mitte, Titel und Schließen-Knopf. Reine Geometrie ist testbar, Zeichnen ist knapp gehalten.

use macroquad::prelude::*;

use crate::hud::Fonts;
use crate::ui::{self, color, rgba, S16, S24};

pub type Rect = (f32, f32, f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    Breed,
    Mill,
    Orders,
    Stats,
    Seedlab,
}

pub const CLOSE_SIZE: f32 = 36.0;
const MARGIN: f32 = 24.0;

/// Karte der gewünschten Größe, mittig im Fenster und nie größer als das Fenster minus Rand.
pub fn card_rect(want_w: f32, want_h: f32, screen: (f32, f32)) -> Rect {
    let w = want_w.min(screen.0 - 2.0 * MARGIN).max(200.0);
    let h = want_h.min(screen.1 - 2.0 * MARGIN).max(160.0);
    ((screen.0 - w) / 2.0, (screen.1 - h) / 2.0, w, h)
}

pub fn close_rect(card: Rect) -> Rect {
    (card.0 + card.2 - CLOSE_SIZE - S16, card.1 + S16, CLOSE_SIZE, CLOSE_SIZE)
}

pub fn inside(r: Rect, p: (f32, f32)) -> bool {
    p.0 >= r.0 && p.0 <= r.0 + r.2 && p.1 >= r.1 && p.1 <= r.1 + r.3
}

pub fn text(s: &str, x: f32, y: f32, size: f32, c: Color, font: Option<&Font>) {
    draw_text_ex(s, x, y, TextParams { font, font_size: size as u16, color: c, ..Default::default() });
}

pub fn text_w(s: &str, size: f32, font: Option<&Font>) -> f32 {
    measure_text(s, font, size as u16, 1.0).width
}

pub fn centered(s: &str, cx: f32, y: f32, size: f32, c: Color, font: Option<&Font>) {
    text(s, cx - text_w(s, size, font) / 2.0, y, size, c, font);
}

/// Hintergrund, Karte, Titel und Schließen-Knopf; liefert die Karte.
pub fn draw_frame(card: Rect, title: &str, subtitle: &str, mouse: (f32, f32), fonts: Fonts) {
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.03, 0.02, 0.02, 0.62));
    let (x, y, w, h) = card;
    ui::rounded(x - 2.0, y - 2.0, w + 4.0, h + 4.0, ui::CARD_RADIUS + 2.0, rgba(color::BORDER, 0.8));
    ui::rounded(x, y, w, h, ui::CARD_RADIUS, rgba(color::BG, 0.98));
    text(title, x + S24, y + S24 + 12.0, 26.0, rgba(color::TEXT, 1.0), fonts.bold);
    if !subtitle.is_empty() {
        text(subtitle, x + S24, y + S24 + 36.0, 15.0, rgba(color::MUTED, 1.0), fonts.body);
    }
    let close = close_rect(card);
    let hot = inside(close, mouse);
    ui::pill(close.0, close.1, close.2, close.3, rgba(if hot { color::HOVER } else { color::SURFACE_HI }, 1.0));
    centered("×", close.0 + close.2 / 2.0, close.1 + 26.0, 26.0, rgba(color::TEXT, 1.0), fonts.bold);
}

/// Knopf (Pille) mit Beschriftung; `enabled = false` zeichnet ihn gedämpft.
pub fn draw_button(rect: Rect, label: &str, enabled: bool, mouse: (f32, f32), fonts: Fonts) {
    let hot = enabled && inside(rect, mouse);
    // Deaktiviert: dunkle Fläche mit Rand, klar abgesetzt von den grauen Zweitknöpfen
    if !enabled {
        ui::pill(rect.0, rect.1, rect.2, rect.3, rgba(color::SURFACE_HI, 1.0));
        ui::pill(rect.0 + 1.5, rect.1 + 1.5, rect.2 - 3.0, rect.3 - 3.0, rgba(color::BG, 1.0));
    } else {
        ui::pill(rect.0, rect.1, rect.2, rect.3, rgba(if hot { color::BRAND_HOVER } else { color::BRAND }, 1.0));
    }
    let fg = if enabled { color::ON_BRAND } else { color::MUTED };
    centered(label, rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0 + 6.0, 17.0, rgba(fg, 1.0), fonts.bold);
}

/// Zweitknopf (z. B. „Ablehnen“): graue Fläche statt Markengrün, damit die Hauptaktion heraussticht.
pub fn draw_secondary_button(rect: Rect, label: &str, enabled: bool, mouse: (f32, f32), fonts: Fonts) {
    if !enabled {
        draw_button(rect, label, false, mouse, fonts);
        return;
    }
    let hot = inside(rect, mouse);
    ui::pill(rect.0, rect.1, rect.2, rect.3, rgba(if hot { color::HOVER } else { color::SURFACE_HI }, 1.0));
    centered(label, rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0 + 6.0, 17.0, rgba(color::TEXT, 1.0), fonts.bold);
}

/// Fortschrittsring (Kreisbogen aus kurzen Linien), `frac` 0..1, beginnt oben.
pub fn draw_ring(cx: f32, cy: f32, r: f32, thickness: f32, frac: f32, c: Color) {
    let steps = 64;
    let upto = (frac.clamp(0.0, 1.0) * steps as f32) as usize;
    let at = |i: usize| {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / steps as f32;
        (cx + a.cos() * r, cy + a.sin() * r)
    };
    for i in 0..upto {
        let (a, b) = (at(i), at(i + 1));
        draw_line(a.0, a.1, b.0, b.1, thickness, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_is_centred_and_never_larger_than_the_window() {
        let c = card_rect(780.0, 560.0, (1400.0, 860.0));
        assert_eq!((c.0, c.1), (310.0, 150.0));
        let small = card_rect(780.0, 560.0, (600.0, 400.0));
        assert!(small.2 <= 552.0 && small.3 <= 352.0, "{small:?}");
        assert!(small.0 >= MARGIN && small.1 >= MARGIN);
    }

    #[test]
    fn the_close_button_sits_inside_the_card_top_right() {
        let card = card_rect(700.0, 500.0, (1400.0, 860.0));
        let close = close_rect(card);
        assert!(close.0 + close.2 <= card.0 + card.2 && close.1 >= card.1);
        assert!(close.2 >= 36.0, "klickbar groß genug");
        assert!(inside(close, (close.0 + 1.0, close.1 + 1.0)) && !inside(close, (card.0, card.1)));
    }
}
