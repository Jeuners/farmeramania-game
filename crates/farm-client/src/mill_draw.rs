//! Mühlenzeile (Reiter und Mühlen-Fenster): Futtersymbol, Name, Dauer und Zutaten als Bestand/Bedarf-Plaketten.

use super::*;
use crate::mill_view;
use crate::ui::{color, rgba};

const PAD: f32 = 12.0;
const ICON_W: f32 = 52.0;
const CHIP_H: f32 = 22.0;
const CHIP_PAD: f32 = 8.0;
const OK_FG: (f32, f32, f32) = (0.62, 0.86, 0.55);

/// Zustand einer Zeile unter dem Zeiger bzw. in der Liste.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MillRow {
    pub hovered: bool,
    pub locked: bool,
    /// Im Mühlen-Fenster gewählt (grün getönt, Bernstein-Rand)
    pub selected: bool,
}

impl Game {
    pub(crate) fn draw_mill_row(&self, item: &ShopItem, rect: (f32, f32, f32, f32), row: MillRow, fonts: hud::Fonts) {
        let MillRow { hovered, locked, selected } = row;
        let (x, y, w, h) = rect;
        let state = self.backend.state();
        let dim = if locked { 0.45 } else { 1.0 };
        let chips = self.catalog.feed_recipe(item.id.parse().unwrap_or(0)).map_or_else(Vec::new, |r| mill_view::chips(&r.ingredients, &state.inventory, shop::display_name));
        let ready = !locked && mill_view::craftable(&chips);
        let bg = if selected { color::SELECTED } else if hovered && !locked { color::HOVER } else if locked { color::SURFACE } else { color::SURFACE_HI };
        if selected {
            ui::rounded(x - 2.0, y - 2.0, w + 4.0, h + 4.0, 14.0, rgba(color::ACCENT, 1.0));
        }
        ui::rounded(x, y, w, h, 12.0, rgba(bg, 1.0));
        if ready {
            ui::rounded(x, y + 10.0, 4.0, h - 20.0, 2.0, rgba(OK_FG, 1.0));
        }
        draw_model_icon_sized(&self.catalog, &item.icon, x + PAD + ICON_W / 2.0, y + h / 2.0 - 4.0, 1.25);
        let tx = x + PAD + ICON_W + 4.0;
        // gesperrt: Levelhinweis statt Dauer oben rechts (unten liegen die Plaketten)
        let (corner, corner_fg, corner_font) =
            if locked { (format!("ab Level {}", item.level), rgba(color::ACCENT, 1.0), fonts.bold) } else { (shop::format_clock(u64::from(item.minutes) * 60), rgba(color::MUTED, dim), fonts.body) };
        let tw = measure_text(&corner, corner_font, 14, 1.0).width;
        text(&corner, x + w - PAD - tw, y + 26.0, 14.0, corner_fg, corner_font);
        let name = crate::mill_ui::feed_label(&shop::display_name(&item.icon));
        let name_w = x + w - PAD - tw - 8.0 - tx;
        let (name, size) = shop::fit_text(&name, name_w, &[16.0, 14.0], |t, s| measure_text(t, fonts.bold, s as u16, 1.0).width);
        text(&name, tx, y + 26.0, size, rgba(color::TEXT, dim), fonts.bold);
        self.draw_chip_line(&chips, (tx, y + 40.0, x + w - PAD - tx), dim, fonts);
    }

    fn draw_chip_line(&self, chips: &[mill_view::IngredientChip], line: (f32, f32, f32), dim: f32, fonts: hud::Fonts) {
        let (x, y, max_w) = line;
        let widths: Vec<f32> = chips.iter().map(|c| measure_text(&c.text, fonts.body, 13, 1.0).width + 2.0 * CHIP_PAD).collect();
        let more = |n: usize| format!("+{}", chips.len() - n);
        let all = mill_view::fit_chips(&widths, max_w) == chips.len();
        let reserve = if all { 0.0 } else { measure_text(more(0), fonts.body, 13, 1.0).width + mill_view::chip_gap() };
        let shown = if all { chips.len() } else { mill_view::fit_chips(&widths, max_w - reserve).min(chips.len().saturating_sub(1)).max(1) };
        let mut cx = x;
        for (chip, w) in chips.iter().zip(&widths).take(shown) {
            let (fg, bg) = if chip.ok { (OK_FG, (0.15, 0.25, 0.15)) } else { (color::DANGER, (0.30, 0.16, 0.14)) };
            ui::pill(cx, y, *w, CHIP_H, rgba(bg, dim));
            text(&chip.text, cx + CHIP_PAD, y + 16.0, 13.0, rgba(fg, dim), fonts.body);
            cx += w + mill_view::chip_gap();
        }
        if !all {
            text(&more(shown), cx, y + 16.0, 13.0, rgba(color::MUTED, dim), fonts.body);
        }
    }
}
