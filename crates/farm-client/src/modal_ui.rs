//! Große Fenster im Spiel: Öffnen/Schließen, Klicks und das Zeichnen der Zuchtstation (Mühle: `mill_window`).

use super::*;
use crate::breed_ui::{self, Action, Hit};
use crate::modal::{self, centered, draw_button, draw_frame, draw_ring, text, Modal};
use crate::ui::{color, rgba};

const COIN: (f32, f32, f32) = (0.9, 0.67, 0.23);

impl Game {
    pub(crate) fn open_modal(&mut self, which: Modal) {
        self.modal = if self.modal == Some(which) { None } else { Some(which) };
    }

    pub(crate) fn draw_modal(&mut self, font: Option<&Font>, bold: Option<&Font>) {
        let fonts = hud::Fonts { body: font, bold };
        match self.modal {
            Some(Modal::Breed) => self.draw_breed(fonts),
            Some(Modal::Orders) => self.draw_orders(fonts),
            Some(Modal::Stats) => self.draw_stats(fonts),
            Some(Modal::Mill) => self.draw_mill(fonts),
            Some(Modal::Seedlab) => self.draw_seedlab(fonts),
            None => {}
        }
    }

    /// Klick bei offenem Fenster; `true`, wenn er verbraucht wurde (immer, solange ein Fenster offen ist).
    pub(crate) fn click_modal(&mut self, mx: f32, my: f32) -> bool {
        match self.modal {
            Some(Modal::Breed) => self.click_breed((mx, my)),
            Some(Modal::Orders) => self.click_orders((mx, my)),
            Some(Modal::Stats) => self.click_stats((mx, my)),
            Some(Modal::Mill) => self.click_mill((mx, my)),
            Some(Modal::Seedlab) => self.click_seedlab((mx, my)),
            None => return false,
        }
        true
    }

    fn breed_layout(&self, count: usize) -> breed_ui::Layout {
        breed_ui::layout(modal::card_rect(breed_ui::CARD_W, breed_ui::CARD_H, (screen_width(), screen_height())), count)
    }

    fn click_breed(&mut self, p: (f32, f32)) {
        let list = breed_ui::species(&self.catalog);
        let layout = self.breed_layout(list.len());
        match breed_ui::hit(&layout, p) {
            None | Some(Hit::Close) => self.modal = None,
            Some(Hit::Species(i)) => self.breed_pick = i,
            Some(Hit::Action) => {
                let Some(sp) = list.get(self.breed_pick) else { return };
                let plan = breed_ui::plan(self.backend.state(), &self.catalog, sp, self.now());
                if let Action::Start(c) | Action::MakeFeed(c) = plan.action {
                    if let Err(e) = self.submit(c) {
                        self.say(e.to_string());
                    }
                }
            }
            Some(Hit::Card) => {}
        }
    }

    fn draw_breed(&mut self, fonts: hud::Fonts) {
        let list = breed_ui::species(&self.catalog);
        if list.is_empty() {
            return;
        }
        self.breed_pick = self.breed_pick.min(list.len() - 1);
        let layout = self.breed_layout(list.len());
        let mouse = pointer();
        let rules = self.catalog.breeding_rules();
        let sub = format!("{} gleiche Tiere + {} Superfutter ergeben eine seltene Rasse", farm_core::PARENTS_PER_BREEDING, rules.superfeed);
        draw_frame(layout.card, "Zuchtstation", &sub, mouse, fonts);
        let now = self.now();
        let state = self.backend.state().clone();
        for (i, (sp, rect)) in list.iter().zip(&layout.species).enumerate() {
            let have = breed_ui::plan(&state, &self.catalog, sp, now);
            self.draw_species_card(sp, *rect, i == self.breed_pick, modal::inside(*rect, mouse), have.parents_have, have.level_ok, fonts);
        }
        let sp = &list[self.breed_pick];
        let plan = breed_ui::plan(&state, &self.catalog, sp, now);
        self.draw_breed_stage(sp, &plan, &layout, fonts);
        let (label, enabled) = match &plan.action {
            Action::Start(_) => (format!("Zucht starten · {} Min.", rules.seconds / 60), true),
            Action::MakeFeed(_) => ("Superfutter herstellen".to_string(), true),
            Action::Blocked(m) => (m.clone(), false),
        };
        draw_button(layout.action, &label, enabled, mouse, fonts);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_species_card(&self, sp: &breed_ui::Species, rect: modal::Rect, selected: bool, hot: bool, have: u32, level_ok: bool, fonts: hud::Fonts) {
        let (x, y, w, h) = rect;
        if selected {
            ui::rounded(x - 2.0, y - 2.0, w + 4.0, h + 4.0, 14.0, rgba(color::ACCENT, 1.0));
        }
        ui::rounded(x, y, w, h, 12.0, rgba(if selected { color::SELECTED } else if hot { color::HOVER } else { color::SURFACE_HI }, 1.0));
        let dim = if level_ok { 1.0 } else { 0.45 };
        draw_animal_symbol(&sp.parent, x + 34.0, y + 38.0, 1.0);
        text("›", x + 62.0, y + 40.0, 24.0, rgba(color::MUTED, dim), fonts.bold);
        draw_animal_symbol(&sp.child, x + 112.0, y + 38.0, 1.0);
        ui::star(x + 94.0, y + 16.0, 6.0, rgba(color::ACCENT, dim));
        let count = if level_ok { format!("{}/{}", have.min(farm_core::PARENTS_PER_BREEDING), farm_core::PARENTS_PER_BREEDING) } else { format!("Lv {}", sp.min_level) };
        let ready = level_ok && have >= farm_core::PARENTS_PER_BREEDING;
        let c = if ready { (0.62, 0.86, 0.55) } else if level_ok { color::MUTED } else { color::ACCENT };
        modal::text(&count, x + w - 12.0 - modal::text_w(&count, 14.0, fonts.bold), y + 22.0, 14.0, rgba(c, 1.0), fonts.bold);
        let names = format!("{} › {}", shop::display_name(&sp.parent), shop::display_name(&sp.child));
        let (names, size) = shop::fit_text(&names, w - 20.0, &[13.0, 12.0], |t, s| modal::text_w(t, s, fonts.body));
        modal::text(&names, x + 10.0, y + h - 8.0, size, rgba(color::TEXT, dim), fonts.body);
    }

    fn draw_breed_stage(&self, sp: &breed_ui::Species, plan: &breed_ui::Plan, l: &breed_ui::Layout, fonts: hud::Fonts) {
        let (sx, sy, sw, _) = l.stage;
        let mid = sx + sw / 2.0;
        let t = get_time() as f32;
        centered(&format!("{}  ›  {}", shop::display_name(&sp.parent), shop::display_name(&sp.child)), mid, sy + 14.0, 22.0, rgba(color::TEXT, 1.0), fonts.bold);
        // vier Elterntiere
        let slot = 64.0;
        let total = 4.0 * slot + 3.0 * 12.0;
        for i in 0..farm_core::PARENTS_PER_BREEDING {
            let x = mid - total / 2.0 + i as f32 * (slot + 12.0);
            let y = sy + 36.0;
            let filled = i < plan.parents_have;
            ui::rounded(x, y, slot, slot, 12.0, rgba(if filled { color::SURFACE_HI } else { color::SURFACE }, 1.0));
            if filled {
                let bob = if self.reduced_motion { 0.0 } else { (t * 3.0 + i as f32).sin() * 1.5 };
                draw_animal_symbol(&sp.parent, x + slot / 2.0, y + 46.0 + bob, 1.3);
            } else {
                centered("?", x + slot / 2.0, y + 42.0, 28.0, rgba(color::BORDER, 1.0), fonts.bold);
            }
        }
        centered(&format!("{} im Lager, {} nötig", plan.parents_have.min(99), farm_core::PARENTS_PER_BREEDING), mid, sy + 122.0, 14.0, rgba(color::MUTED, 1.0), fonts.body);
        // Superfutter
        let fy = sy + 140.0;
        for i in 0..plan.feed_need {
            let x = mid - (plan.feed_need as f32 * 52.0 + (plan.feed_need - 1) as f32 * 8.0) / 2.0 + i as f32 * 60.0;
            let filled = i < plan.feed_have;
            ui::rounded(x, fy, 52.0, 40.0, 10.0, rgba(if filled { color::SURFACE_HI } else { color::SURFACE }, 1.0));
            let c = if filled { color::ACCENT } else { color::BORDER };
            draw_circle(x + 26.0, fy + 20.0, 11.0, rgba(c, 1.0));
            centered("S", x + 26.0, fy + 26.0, 15.0, rgba(color::BG, 1.0), fonts.bold);
        }
        centered(&format!("Superfutter {}/{}", plan.feed_have.min(99), plan.feed_need), mid, fy + 60.0, 14.0, rgba(color::MUTED, 1.0), fonts.body);
        // Kind auf dem Sockel
        let (cx, cy) = (mid, sy + 285.0);
        draw_circle(cx, cy, 68.0, rgba(color::SURFACE, 1.0));
        let child = plan.running_child.as_deref().unwrap_or(&sp.child);
        let frac = plan.running.map(|(left, total)| 1.0 - left as f32 / total.max(1) as f32);
        draw_ring(cx, cy, 68.0, 6.0, 1.0, rgba(color::SURFACE_HI, 1.0));
        match frac {
            Some(f) => {
                draw_ring(cx, cy, 68.0, 6.0, f, rgba(color::ACCENT, 1.0));
                let pulse = if self.reduced_motion { 0.0 } else { (t * 4.0).sin() * 2.0 };
                draw_animal_symbol(child, cx, cy + 26.0 + pulse, 2.9);
                let left = plan.running.map_or(0, |(l, _)| l);
                centered(&shop::format_clock(left), cx, cy + 98.0, 22.0, rgba(color::ACCENT, 1.0), fonts.bold);
            }
            None => {
                draw_animal_symbol(child, cx, cy + 26.0, 2.9);
                centered("wartet auf Eltern", cx, cy + 98.0, 15.0, rgba(color::MUTED, 1.0), fonts.body);
            }
        }
        let _ = COIN;
    }
}
