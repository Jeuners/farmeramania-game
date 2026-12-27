//! Auftragsfenster und Statistikseite (Zeichnen und Klicks).

use super::*;
use crate::modal::{self, centered, draw_button, draw_frame, text, text_w};
use crate::orders_ui::{self, Hit};
use crate::stats_ui;
use crate::ui::{color, rgba, S16, S8};

const GREEN: (f32, f32, f32) = (0.62, 0.86, 0.55);

impl Game {
    fn orders_layout(&self) -> orders_ui::Layout {
        let rows = self.backend.state().freight.order.as_ref().map_or(0, |o| o.lines.len());
        let card = modal::card_rect(orders_ui::CARD_W, orders_ui::card_height(rows), (screen_width(), screen_height()));
        orders_ui::layout(card, rows)
    }

    pub(crate) fn click_orders(&mut self, p: (f32, f32)) {
        let layout = self.orders_layout();
        let command = match orders_ui::hit(&layout, p) {
            None | Some(Hit::Close) => {
                self.modal = None;
                return;
            }
            Some(Hit::Deliver) => Command::FreightDeliver,
            Some(Hit::Decline) => Command::FreightDecline,
            Some(Hit::Helper) => {
                self.toggle_helper();
                return;
            }
            Some(Hit::Card) => return,
        };
        if let Err(e) = self.submit(command) {
            self.say(e.to_string());
        }
    }

    pub(crate) fn draw_orders(&mut self, fonts: hud::Fonts) {
        let layout = self.orders_layout();
        let mouse = pointer();
        let state = self.backend.state().clone();
        let sub = format!("{} Aufträge erledigt", state.freight.delivered);
        draw_frame(layout.card, "Frachtauftrag", &sub, mouse, fonts);
        let Some(order) = state.freight.order.as_ref() else {
            let (x, y, w, _) = layout.card;
            centered("Gerade liegt kein Auftrag an.", x + w / 2.0, y + 150.0, 20.0, rgba(color::TEXT, 1.0), fonts.bold);
            centered("Der Zug bringt beim nächsten Halt einen neuen.", x + w / 2.0, y + 180.0, 16.0, rgba(color::MUTED, 1.0), fonts.body);
            self.draw_order_buttons(&layout, false, false, mouse, fonts);
            return;
        };
        for ((ware, need), rect) in order.lines.iter().zip(&layout.rows) {
            let have = farm_core::freight_have(&state, ware);
            self.draw_order_row(ware, have, *need, *rect, fonts);
        }
        let (x, _, w, h) = layout.card;
        let ry = layout.deliver.1 - 44.0;
        text(&format!("Belohnung  +{} Münzen   +{} XP", money(order.reward_centi), money(order.xp_centi)), x + 24.0, ry, 18.0, rgba(color::ACCENT, 1.0), fonts.bold);
        let complete = order.lines.iter().all(|(id, need)| farm_core::freight_have(&state, id) >= *need);
        self.draw_order_buttons(&layout, true, complete, mouse, fonts);
        let _ = (w, h);
    }

    fn draw_order_row(&self, ware: &str, have: u32, need: u32, rect: modal::Rect, fonts: hud::Fonts) {
        let (x, y, w, h) = rect;
        ui::rounded(x, y, w, h, 12.0, rgba(color::SURFACE_HI, 1.0));
        match farm_core::variety_line(ware).and_then(|v| self.backend.state().seedlab.variety(v)) {
            Some(v) => crate::seedlab_window::draw_plant_icon(&self.catalog, &v.base, Some(v.genome), x + 34.0, y + 40.0, 1.6),
            None => draw_model_icon_sized(&self.catalog, ware, x + 34.0, y + 34.0, 1.2),
        }
        let done = have >= need;
        let bar = (x + w - 250.0, y + h / 2.0 - 7.0, 160.0, 14.0);
        let room = bar.0 - S16 - (x + 72.0);
        let (name, size) = shop::fit_text(&self.ware_label(ware), room, &[19.0, 16.0], |t, s| text_w(t, s, fonts.bold));
        text(&name, x + 72.0, y + 26.0, size, rgba(color::TEXT, 1.0), fonts.bold);
        let (hint, _) = shop::fit_text(&orders_ui::grow_hint(&self.catalog, ware), room, &[14.0], |t, s| text_w(t, s, fonts.body));
        text(&hint, x + 72.0, y + 48.0, 14.0, rgba(color::MUTED, 1.0), fonts.body);
        ui::pill(bar.0, bar.1, bar.2, bar.3, rgba(color::SURFACE, 1.0));
        let frac = (have.min(need) as f32 / need.max(1) as f32).clamp(0.0, 1.0);
        if frac > 0.0 {
            ui::pill(bar.0, bar.1, (bar.2 * frac).max(bar.3), bar.3, rgba(if done { GREEN } else { color::ACCENT }, 1.0));
        }
        let label = format!("{} / {}", have.min(need), need);
        text(&label, x + w - 16.0 - text_w(&label, 18.0, fonts.bold), y + h / 2.0 + 6.0, 18.0, rgba(if done { GREEN } else { color::TEXT }, 1.0), fonts.bold);
    }

    fn draw_order_buttons(&self, l: &orders_ui::Layout, has_order: bool, complete: bool, mouse: (f32, f32), fonts: hud::Fonts) {
        draw_button(l.deliver, "Liefern", has_order && complete, mouse, fonts);
        modal::draw_secondary_button(l.decline, "Ablehnen", has_order, mouse, fonts);
        let label = if self.helper.on { "Helfer: AN" } else { "Helfer: AUS" };
        let rect = l.helper;
        let hot = modal::inside(rect, mouse);
        let bg = if self.helper.on { color::ACCENT } else if hot { color::HOVER } else { color::SURFACE_HI };
        ui::pill(rect.0, rect.1, rect.2, rect.3, rgba(bg, 1.0));
        let fg = if self.helper.on { color::BG } else { color::TEXT };
        centered(label, rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0 + 6.0, 17.0, rgba(fg, 1.0), fonts.bold);
        let note = if self.helper.on { format!("Helfer: {}", self.helper.note) } else { "Der Helfer pflanzt, erntet und liefert den Auftrag selbstständig.".to_string() };
        let (note, _) = shop::fit_text(&note, l.card.2 - 48.0, &[15.0], |t, s| text_w(t, s, fonts.body));
        text(&note, l.card.0 + 24.0, l.deliver.1 - 12.0, 15.0, rgba(color::MUTED, 1.0), fonts.body);
    }

    /// Statistik-Fenster: ab Level 50 eine dritte Reihe mit der Saatstube.
    fn stats_card(&self) -> modal::Rect {
        let extra = if self.backend.state().level(&self.catalog) >= farm_core::SEEDLAB_LEVEL { 84.0 } else { 0.0 };
        modal::card_rect(stats_ui::CARD_W, stats_ui::CARD_H + extra, (screen_width(), screen_height()))
    }

    pub(crate) fn click_stats(&mut self, p: (f32, f32)) {
        let card = self.stats_card();
        if !modal::inside(card, p) || modal::inside(modal::close_rect(card), p) {
            self.modal = None;
        }
    }

    pub(crate) fn draw_stats(&mut self, fonts: hud::Fonts) {
        let card = self.stats_card();
        draw_frame(card, "Statistik", "Was du auf deiner Farm bisher geschafft hast", pointer(), fonts);
        let s = &self.backend.state().stats;
        let harvested: u64 = s.harvested.values().sum();
        let sold: u64 = s.sold.values().sum();
        let mut tiles: Vec<(&str, String)> = vec![
            ("Gepflanzt", hud::format_int(s.planted)),
            ("Geerntet", hud::format_int(harvested)),
            ("Verkauft", hud::format_int(sold)),
            ("Aufträge", hud::format_int(s.freight_done)),
            ("Verdient", money(s.coins_earned_centi)),
            ("Ausgegeben", money(s.coins_spent_centi)),
            ("Zuchten", hud::format_int(s.bred)),
            ("Erfahrung", hud::format_int(s.xp_centi_gained / 100)),
        ];
        let state = self.backend.state();
        if state.level(&self.catalog) >= farm_core::SEEDLAB_LEVEL {
            let m = state.seedlab.show.medals;
            let title = if state.level(&self.catalog) >= 100 { "Saatmeister" } else { "ab Level 100" }.to_string();
            tiles.extend([
                ("Kreuzungen", hud::format_int(s.crosses)),
                ("Sorten im Buch", format!("{} / {}", state.seedlab.varieties.len(), farm_core::BOOK_SIZE)),
                ("Schleifen G/S/B", format!("{} / {} / {}", m[2], m[1], m[0])),
                ("Titel", title),
            ]);
        }
        let (x0, y0) = (card.0 + 24.0, card.1 + 96.0);
        let tile_w = (card.2 - 48.0 - 3.0 * 12.0) / 4.0;
        for (i, (label, value)) in tiles.iter().enumerate() {
            let (col, row) = (i % 4, i / 4);
            let (x, y) = (x0 + col as f32 * (tile_w + 12.0), y0 + row as f32 * 84.0);
            ui::rounded(x, y, tile_w, 72.0, 12.0, rgba(color::SURFACE_HI, 1.0));
            text(label, x + 14.0, y + 24.0, 14.0, rgba(color::MUTED, 1.0), fonts.body);
            let (value, size) = shop::fit_text(value, tile_w - 28.0, &[22.0, 18.0], |t, s| text_w(t, s, fonts.bold));
            text(&value, x + 14.0, y + 54.0, size, rgba(color::TEXT, 1.0), fonts.bold);
        }
        let half = (card.2 - 48.0 - 24.0) / 2.0;
        let by = y0 + 190.0 + if tiles.len() > 8 { 84.0 } else { 0.0 };
        self.draw_top_list("Meistgeerntet", &s.harvested, (x0, by, half), fonts);
        self.draw_top_list("Meistverkauft", &s.sold, (x0 + half + 24.0, by, half), fonts);
        let found = self.people.deposit();
        if found.total() > 0 {
            let line = format!("Jeuners Pfandfunde: {} ({} Flaschen, {} Dosen)", hud::format_int(u64::from(found.total())), found.bottles, found.cans);
            text(&line, x0, card.1 + card.3 - 18.0, 15.0, rgba(color::MUTED, 1.0), fonts.body);
        }
    }

    /// Titel und bis zu fünf Balken mit Symbol, Name und Menge.
    fn draw_top_list(&self, title: &str, map: &std::collections::BTreeMap<String, u64>, area: (f32, f32, f32), fonts: hud::Fonts) {
        let (x0, by, width) = area;
        text(title, x0, by, 18.0, rgba(color::ACCENT, 1.0), fonts.bold);
        let top = stats_ui::top(map, 5);
        if top.is_empty() {
            text("Noch nichts.", x0, by + 34.0, 16.0, rgba(color::MUTED, 1.0), fonts.body);
            return;
        }
        let max = top.first().map_or(0, |t| t.1);
        for (i, (item, count)) in top.iter().enumerate() {
            let y = by + 14.0 + i as f32 * 44.0;
            draw_model_icon_sized(&self.catalog, item, x0 + 18.0, y + 22.0, 0.9);
            let n = hud::format_int(*count);
            let room = width - 44.0 - text_w(&n, 15.0, fonts.bold) - S8;
            let (name, _) = shop::fit_text(&names::ware_name(item), room, &[15.0], |t, s| text_w(t, s, fonts.body));
            text(&name, x0 + 44.0, y + 20.0, 15.0, rgba(color::TEXT, 1.0), fonts.body);
            text(&n, x0 + width - text_w(&n, 15.0, fonts.bold), y + 20.0, 15.0, rgba(color::TEXT, 1.0), fonts.bold);
            let bar = (x0 + 44.0, y + 26.0, width - 44.0, 8.0);
            ui::pill(bar.0, bar.1, bar.2, bar.3, rgba(color::SURFACE, 1.0));
            ui::pill(bar.0, bar.1, (bar.2 * stats_ui::bar_fraction(*count, max)).max(bar.3), bar.3, rgba(color::BRAND, 1.0));
        }
    }
}
