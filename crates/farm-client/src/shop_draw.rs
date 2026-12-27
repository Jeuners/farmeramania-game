//! Seitenleiste als Kartenraster: Reiter, Karten mit Symbol/Name/Preis, gesperrte Einträge abgedunkelt.

use super::*;
use crate::shop_grid::{self, Slot};
use crate::ui::{color, rgba};

const COIN: (f32, f32, f32) = (0.9, 0.67, 0.23);
/// Innenabstand der Karten und Lage der Zeilen (Grundlinien) ab Kartenoberkante.
const CARD_PAD: f32 = 10.0;
const CARD_ICON_Y: f32 = 42.0;
const CARD_NAME_Y: f32 = 72.0;
const CARD_SUB_Y: f32 = 88.0;
const BADGE_H: f32 = 18.0;
const BADGE_INSET: f32 = 5.0;

/// Lagerzahl als kleine Plakette bündig in der rechten oberen Ecke (über dem Symbol, ohne es zu berühren).
fn draw_stock_badge(have: u32, card: (f32, f32, f32), fonts: hud::Fonts) {
    if have == 0 {
        return; // „Lager 0“ auf jeder Karte wäre nur Unruhe
    }
    let (x, y, w) = card;
    let label = format!("Lager {have}");
    let lw = measure_text(&label, fonts.bold, 12, 1.0).width + 12.0;
    let (bx, by) = (x + w - BADGE_INSET - lw, y + BADGE_INSET);
    ui::pill(bx, by, lw, BADGE_H, rgba(color::BG, 0.9));
    centered(&label, bx + lw / 2.0, by + 13.0, 12.0, rgba(color::ACCENT, 1.0), fonts.bold);
}

fn centered(s: &str, cx: f32, y: f32, size: f32, c: Color, font: Option<&Font>) {
    let w = measure_text(s, font, size as u16, 1.0).width;
    text(s, cx - w / 2.0, y, size, c, font);
}

impl Game {
    /// Liste des Reiters samt Anordnung; gesperrte Einträge (Level zu niedrig) stehen am Ende.
    pub(crate) fn shop_grid(&self) -> (Vec<ShopItem>, shop_grid::Grid) {
        let items = self.list();
        let level = self.backend.state().level(&self.catalog);
        let locked: Vec<bool> = items.iter().map(|i| i.level > level).collect();
        let grid = if matches!(TABS[self.tab], Tab::Mill) {
            shop_grid::build_with(PANEL_W, &locked, 1, crate::mill_view::MILL_ROW_H)
        } else {
            shop_grid::build(PANEL_W, &locked)
        };
        (items, grid)
    }

    pub(crate) fn shop_view_h(&self) -> f32 {
        screen_height() - HUD_H - FOOTER_H - PANEL_HEADER
    }

    pub(crate) fn draw_shop(&mut self, font: Option<&Font>, bold: Option<&Font>) {
        let x0 = self.panel_x();
        let fonts = hud::Fonts { body: font, bold };
        let panel_h = screen_height() - HUD_H - FOOTER_H;
        let below = (0.075, 0.065, 0.05); // Verlauf nach unten, damit das Panel Tiefe bekommt
        ui::vgradient(x0, HUD_H, PANEL_W, panel_h, color::SURFACE, below);
        draw_rectangle(x0, HUD_H, 1.0, panel_h, rgba(color::BORDER, 0.7));
        draw_rectangle(x0 + 2.0, HUD_H, 1.0, panel_h, rgba(color::TEXT, 0.04));
        let top = HUD_H + PANEL_HEADER;
        let view_h = self.shop_view_h();
        let (items, grid) = self.shop_grid();
        self.shop_scroll = shop_grid::clamp_scroll(self.shop_scroll, grid.content_h, view_h);
        let (mx, my) = pointer();
        let rel = (mx - x0, my - top + self.shop_scroll);
        let hovered = (mx >= x0 && my >= top && my < top + view_h).then(|| shop_grid::card_at(&grid, rel)).flatten();
        for slot in &grid.slots {
            match slot {
                Slot::Header { y, label } => {
                    let sy = top + y - self.shop_scroll;
                    if sy >= top && sy + shop_grid::HEADER_H <= top + view_h {
                        text(label, x0 + shop_grid::GAP + 4.0, sy + 20.0, 15.0, rgba(color::MUTED, 1.0), fonts.bold);
                        draw_rectangle(x0 + shop_grid::GAP, sy + shop_grid::HEADER_H - 4.0, PANEL_W - 2.0 * shop_grid::GAP, 1.0, rgba(color::BORDER, 0.6));
                    }
                }
                Slot::Card { index, rect } => {
                    let (cx, cy, cw, ch) = *rect;
                    let sy = top + cy - self.shop_scroll;
                    if sy + ch < top || sy > top + view_h {
                        continue;
                    }
                    self.draw_card(&items[*index], (x0 + cx, sy, cw, ch), hovered == Some(*index), fonts);
                }
            }
        }
        // Reiter und Fußleiste überdecken, was oben/unten aus der Liste ragt (gleicher Verlauf, damit nichts aufblitzt)
        ui::vgradient_span((x0 + 1.0, HUD_H, PANEL_W, PANEL_HEADER), (HUD_H, panel_h), color::SURFACE, below);
        let widths: Vec<f32> = TABS.iter().map(|t| hud::tab_label_w(t.label(), fonts)).collect();
        self.tab_cells = shop_grid::tab_cells(&widths, PANEL_W);
        let hovered_tab = (my >= HUD_H && my < top).then(|| shop_grid::tab_at(&self.tab_cells, mx - x0)).flatten();
        for (i, (tab, (cx, cw))) in TABS.iter().zip(&self.tab_cells).enumerate() {
            let look = hud::TabLook { active: i == self.tab, hovered: hovered_tab == Some(i) };
            hud::draw_tab((x0 + cx, HUD_H, *cw, PANEL_HEADER), tab.label(), look, fonts);
        }
        ui::vgradient_span((x0 + 1.0, top + view_h, PANEL_W, FOOTER_H), (HUD_H, panel_h), color::SURFACE, below);
        if grid.content_h > view_h {
            let track = view_h - 8.0;
            let thumb = (view_h / grid.content_h * track).max(28.0);
            let ty = top + 4.0 + (self.shop_scroll / (grid.content_h - view_h)) * (track - thumb);
            ui::rounded(x0 + PANEL_W - 6.0, ty, 4.0, thumb, 2.0, rgba(color::BORDER, 0.8));
        }
    }

    fn draw_card(&self, item: &ShopItem, rect: (f32, f32, f32, f32), hovered: bool, fonts: hud::Fonts) {
        let (x, y, w, h) = rect;
        let state = self.backend.state();
        let level = state.level(&self.catalog);
        let locked = item.level > level;
        let tab = TABS[self.tab];
        if matches!(tab, Tab::Mill) {
            return self.draw_mill_row(item, rect, crate::mill_draw::MillRow { hovered, locked, selected: false }, fonts);
        }
        let selected = !matches!(tab, Tab::Mill | Tab::Market) && self.selected.as_deref() == Some(item.id.as_str());
        let bg = if selected { color::SELECTED } else if hovered && !locked { color::HOVER } else if locked { color::SURFACE } else { color::SURFACE_HI };
        if selected {
            ui::rounded(x - 2.0, y - 2.0, w + 4.0, h + 4.0, 14.0, rgba(color::ACCENT, 1.0));
        }
        ui::soft_shadow(x, y, w, h, 12.0, if hovered { 0.30 } else { 0.18 }); // Karte liegt auf dem Panel
        // Rand: schmale Lichtkante oben und an den Seiten, Fläche darunter
        let lit = ((bg.0 * 1.28).min(1.0), (bg.1 * 1.28).min(1.0), (bg.2 * 1.28).min(1.0));
        ui::rounded(x, y, w, h, 12.0, rgba(lit, 1.0));
        ui::rounded(x, y + 1.0, w, h - 1.5, 11.0, rgba(bg, 1.0));
        let dim = if locked { 0.45 } else { 1.0 };
        let text_c = rgba(color::TEXT, dim);
        let muted = rgba(color::MUTED, dim);
        let name = match tab {
            Tab::Mill => format!("{}-Futter", shop::display_name(&item.icon)),
            _ => shop::display_name(&item.id),
        };
        let inner = w - 2.0 * CARD_PAD;
        let cx = x + w / 2.0;
        draw_model_icon_sized(&self.catalog, &item.icon, cx, y + CARD_ICON_Y, 1.55);
        let (name, name_size) = shop::fit_text(&name, inner, &[16.0, 14.0], |t, s| measure_text(t, fonts.bold, s as u16, 1.0).width);
        centered(&name, cx, y + CARD_NAME_Y, name_size, text_c, fonts.bold);
        let sub_y = y + CARD_SUB_Y;
        match tab {
            Tab::Mill => self.draw_ingredients(item, (cx, sub_y, inner), dim, fonts.body),
            Tab::Market => centered("10 Stück", cx, sub_y, 13.0, muted, fonts.body),
            _ if !item.yield_text.is_empty() => {
                let (sub, _) = shop::fit_text(&item.yield_text, inner, &[13.0], |t, s| measure_text(t, fonts.body, s as u16, 1.0).width);
                centered(&sub, cx, sub_y, 13.0, muted, fonts.body);
            }
            _ => {}
        }
        self.draw_card_bottom(item, rect, dim, fonts);
        if !locked && !item.ware.is_empty() {
            let have = state.inventory.get(&item.ware).copied().unwrap_or(0);
            draw_stock_badge(have, (x, y, w), fonts);
        }
        if locked {
            let label = format!("ab Level {}", item.level);
            let lw = measure_text(&label, fonts.bold, 14, 1.0).width + 2.0 * CARD_PAD;
            ui::pill(cx - lw / 2.0, y + 6.0, lw, 22.0, rgba(color::BG, 0.92));
            centered(&label, cx, y + 22.0, 14.0, rgba(color::ACCENT, 1.0), fonts.bold);
        }
    }

    /// Unterste Zeile: Preis links, Dauer rechts, gemeinsame Grundlinie.
    fn draw_card_bottom(&self, item: &ShopItem, rect: (f32, f32, f32, f32), dim: f32, fonts: hud::Fonts) {
        let (x, y, w, h) = rect;
        let coins = self.backend.state().coins;
        let muted = rgba(color::MUTED, dim);
        let bottom = y + h - CARD_PAD;
        match TABS[self.tab] {
            Tab::Mill => centered(&shop::format_clock(u64::from(item.minutes) * 60), x + w / 2.0, bottom, 14.0, muted, fonts.body),
            Tab::Market => self.draw_price(item.price_centi * u64::from(BUY_BATCH), x + CARD_PAD, bottom, coins, dim, fonts),
            _ => {
                self.draw_price(item.price_centi, x + CARD_PAD, bottom, coins, dim, fonts);
                let dur = shop::format_duration(item.minutes);
                if !dur.is_empty() {
                    let dw = measure_text(&dur, fonts.body, 14, 1.0).width;
                    text(&dur, x + w - CARD_PAD - dw, bottom, 14.0, muted, fonts.body);
                }
            }
        }
    }

    fn draw_price(&self, centi: u64, x: f32, baseline: f32, coins: u64, dim: f32, fonts: hud::Fonts) {
        draw_circle(x + 5.0, baseline - 5.0, 5.5, rgba(COIN, dim));
        let c = if centi > coins { color::DANGER } else { color::TEXT };
        let label = money(centi);
        let label = label.strip_suffix(",00").unwrap_or(&label);
        text(label, x + 15.0, baseline, 15.0, rgba(c, dim), fonts.bold);
    }

    /// Zutaten einer Mühlenkarte, grün wenn im Lager genug, sonst rot.
    fn draw_ingredients(&self, item: &ShopItem, line: (f32, f32, f32), dim: f32, font: Option<&Font>) {
        let (cx, y, max_w) = line;
        let Some(recipe) = item.id.parse::<u32>().ok().and_then(|id| self.catalog.feed_recipe(id)) else { return };
        let state = self.backend.state();
        let parts: Vec<(String, bool)> = recipe
            .ingredients
            .iter()
            .map(|(ware, need)| (format!("{need}× {}", names::ware_name(ware)), state.inventory.get(ware).copied().unwrap_or(0) >= *need))
            .collect();
        let gap = 6.0;
        let widths: Vec<f32> = parts.iter().map(|(t, _)| measure_text(t, font, 13, 1.0).width).collect();
        // Passt nicht alles in die Karte, stehen die ersten Zutaten da und „+N“ dahinter
        let all = hud::fit_count(&widths, gap, max_w) == parts.len();
        let more = |n: usize| format!("+{}", parts.len() - n);
        let more_w = measure_text(more(0), font, 13, 1.0).width + gap;
        let shown = if all { parts.len() } else { hud::fit_count(&widths, gap, max_w - more_w) };
        let total = widths[..shown].iter().sum::<f32>() + gap * shown.saturating_sub(1) as f32 + if all { 0.0 } else { more_w };
        let mut x = cx - total / 2.0;
        for ((t, ok), w) in parts.iter().zip(&widths).take(shown) {
            let c = if *ok { (0.62, 0.86, 0.55) } else { color::DANGER };
            text(t, x, y, 13.0, rgba(c, dim), font);
            x += w + gap;
        }
        if !all {
            text(&more(shown), x, y, 13.0, rgba(color::MUTED, dim), font);
        }
    }

    pub(crate) fn click_shop(&mut self, mx: f32, my: f32) {
        let top = HUD_H + PANEL_HEADER;
        if my < top {
            let cells = if self.tab_cells.is_empty() { shop_grid::tab_cells(&[0.0; TABS.len()], PANEL_W) } else { self.tab_cells.clone() };
            let Some(index) = shop_grid::tab_at(&cells, mx - self.panel_x()) else { return };
            if index != self.tab {
                self.tab = index;
                self.shop_scroll = 0.0;
            }
            return;
        }
        let (items, grid) = self.shop_grid();
        let Some(row) = shop_grid::card_at(&grid, (mx - self.panel_x(), my - top + self.shop_scroll)) else { return };
        let level = self.backend.state().level(&self.catalog);
        let item = &items[row];
        let command = match TABS[self.tab] {
            Tab::Mill => item.id.parse::<u32>().ok().map(|recipe| Command::MillQueue { recipe }),
            Tab::Market => Some(Command::BuyGoods { item: item.id.clone(), quantity: BUY_BATCH }),
            _ => None,
        };
        if let Some(command) = command {
            if let Err(e) = self.submit(command) {
                self.say(e.to_string());
            }
            return;
        }
        if item.level > level {
            let text = format!("{} braucht Level {} (du bist Level {level})", shop::display_name(&item.id), item.level);
            self.say(text);
        } else {
            self.selected = Some(item.id.clone());
        }
    }
}
