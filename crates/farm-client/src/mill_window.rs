//! Mühlen-Fenster (Taste M): Zeichnen und Klicks. Anordnung, Bestellung und Texte stehen in `mill_ui`,
//! die Szene in `mill_scene`; die Rezeptzeilen teilt sich das Fenster mit dem Mühlenreiter.

use farm_core::FeedRecipe;

use super::*;
use crate::mill_ui::{self, Hit, Qty, Slot};
use crate::modal::{self, centered, draw_button, draw_frame, text, text_w};
use crate::ui::{color, rgba, S16, S8};

const GREEN: (f32, f32, f32) = (0.62, 0.86, 0.55);
const SUBTITLE: &str = "Zutaten aus dem Lager zu Futter mahlen – ein Stapel läuft Auftrag für Auftrag ab";
const TIP_SIZE: f32 = 14.0;
const TIP_LINE_H: f32 = 20.0;

impl Game {
    fn mill_layout(&self) -> mill_ui::Layout {
        let places = self.catalog.mill_queue_size().max(self.backend.state().mill.queue.len());
        mill_ui::layout(modal::card_rect(mill_ui::CARD_W, mill_ui::CARD_H, (screen_width(), screen_height())), places)
    }

    /// Stand jetzt: fertige Aufträge liegen schon im Futterlager.
    fn mill_view(&self) -> GameState {
        self.backend.state().settle(&self.catalog, self.now()).0
    }

    fn mill_recipes(&self, level: u32) -> Vec<FeedRecipe> {
        mill_ui::ordered(self.catalog.feed_recipes(), level).into_iter().cloned().collect()
    }

    /// Gewähltes Rezept; ohne Wahl das erste der Liste.
    fn mill_picked<'a>(&self, list: &'a [FeedRecipe]) -> Option<&'a FeedRecipe> {
        self.mill.pick.and_then(|id| list.iter().find(|r| r.id == id)).or_else(|| list.first())
    }

    /// Mausrad über der Rezeptliste blättert zeilenweise.
    pub(crate) fn mill_wheel(&mut self, p: (f32, f32)) {
        let wheel = mouse_wheel().1;
        let l = self.mill_layout();
        let list_area = (l.pager.0, l.pager.1, l.pager.2, l.feed.1 - l.pager.1);
        if wheel == 0.0 || !modal::inside(list_area, p) {
            return;
        }
        let total = self.catalog.feed_recipes().len();
        let next = if wheel > 0.0 { self.mill.first_row.saturating_sub(1) } else { self.mill.first_row + 1 };
        self.mill.first_row = mill_ui::clamp_first(next, total, l.rows.len());
    }

    pub(crate) fn click_mill(&mut self, p: (f32, f32)) {
        let view = self.mill_view();
        let l = self.mill_layout();
        let list = self.mill_recipes(view.level(&self.catalog));
        let page = l.rows.len();
        match mill_ui::hit(&l, p, view.mill.queue.len()) {
            None | Some(Hit::Close) => self.modal = None,
            Some(Hit::PageUp) => self.mill.first_row = self.mill.first_row.saturating_sub(page),
            Some(Hit::PageDown) => self.mill.first_row = mill_ui::clamp_first(self.mill.first_row + page, list.len(), page),
            Some(Hit::Row(i)) => self.mill.pick = list.get(self.mill.first_row + i).map(|r| r.id).or(self.mill.pick),
            Some(Hit::Qty(q)) => self.mill.qty = q,
            Some(Hit::Cancel(index)) => {
                if let Err(e) = self.submit(Command::MillCancel { index }) {
                    self.say(mill_ui::reason(&e));
                }
            }
            Some(Hit::Start) => self.start_mill_stack(&view, &list),
            Some(Hit::Slot(_) | Hit::Card) => {}
        }
    }

    /// Plant die gewählte Menge nacheinander ein; beim ersten Fehler steht der Grund in der Meldung.
    fn start_mill_stack(&mut self, view: &GameState, list: &[FeedRecipe]) {
        let Some(recipe) = self.mill_picked(list).cloned() else { return };
        let order = mill_ui::order(view, &self.catalog, &recipe, self.mill.qty);
        if let Some(why) = order.blocked {
            self.say(why);
            return;
        }
        let label = mill_ui::feed_label(&shop::display_name(&recipe.feed));
        for done in 0..order.count {
            if let Err(e) = self.submit(Command::MillQueue { recipe: recipe.id }) {
                self.say(format!("{done} von {} eingeplant – {}", order.count, mill_ui::reason(&e)));
                return;
            }
        }
        self.say(format!("{}× {label} im Stapel", order.count));
    }

    pub(crate) fn draw_mill(&mut self, fonts: hud::Fonts) {
        let l = self.mill_layout();
        let mouse = pointer();
        let now = self.now();
        let view = self.mill_view();
        let level = view.level(&self.catalog);
        let list = self.mill_recipes(level);
        self.mill.first_row = mill_ui::clamp_first(self.mill.first_row, list.len(), l.rows.len());
        draw_frame(l.card, "Mühle", SUBTITLE, mouse, fonts);
        let picked = self.mill_picked(&list).map(|r| r.id);
        self.draw_mill_list(&l, &list, level, picked, fonts);
        let slots = mill_ui::slots(&view, &self.catalog, now);
        self.draw_mill_scene(&l, &view, &slots);
        self.draw_mill_stack(&l, &view, &slots, now, fonts);
        if let Some(recipe) = self.mill_picked(&list) {
            self.draw_mill_order(&l, &view, recipe, fonts);
        }
        self.draw_mill_feed(&l, &view, fonts);
        self.draw_mill_tip(&l, &view, &list, &slots, fonts);
    }

    fn draw_mill_list(&self, l: &mill_ui::Layout, list: &[FeedRecipe], level: u32, picked: Option<u32>, fonts: hud::Fonts) {
        let mouse = pointer();
        let (first, page) = (self.mill.first_row, l.rows.len());
        let last = (first + page).min(list.len());
        let head = format!("Rezepte {}–{last} von {}", first + 1, list.len());
        text(&head, l.pager.0, l.pager.1 + 24.0, 16.0, rgba(color::MUTED, 1.0), fonts.bold);
        draw_pager_button(l.page_up, true, first > 0, mouse);
        draw_pager_button(l.page_down, false, last < list.len(), mouse);
        let items = &self.shops[mill_tab()];
        for (recipe, rect) in list[first..last].iter().zip(&l.rows) {
            let Some(item) = items.iter().find(|i| i.id == recipe.id.to_string()) else { continue };
            let row = crate::mill_draw::MillRow { hovered: modal::inside(*rect, mouse), locked: recipe.min_level > level, selected: picked == Some(recipe.id) };
            self.draw_mill_row(item, *rect, row, fonts);
        }
    }

    fn draw_mill_scene(&self, l: &mill_ui::Layout, view: &GameState, slots: &[Slot]) {
        let frac = match slots.first() {
            Some(Slot::Running { frac, .. }) => *frac,
            _ => 0.0,
        };
        let state = crate::mill_scene::SceneState {
            busy: !view.mill.queue.is_empty(),
            frac,
            sacks: view.feed.values().sum(),
            time: if self.reduced_motion { 0.0 } else { get_time() as f32 },
        };
        crate::mill_scene::draw(l.scene, &state);
    }

    fn draw_mill_stack(&self, l: &mill_ui::Layout, view: &GameState, slots: &[Slot], now: u64, fonts: hud::Fonts) {
        let used = view.mill.queue.len();
        let title = mill_ui::stack_title(used, slots.len(), view.mill.stack_left(&self.catalog, now));
        text(&title, l.stack_head.0, l.stack_head.1 + 20.0, 18.0, rgba(color::TEXT, 1.0), fonts.bold);
        let room = l.stack_head.2 - text_w(&title, 18.0, fonts.bold) - S16;
        let (hint, _) = shop::fit_text("× nimmt wartende Aufträge heraus", room, &[14.0], |t, s| text_w(t, s, fonts.body));
        if room > S16 {
            text(&hint, l.stack_head.0 + l.stack_head.2 - text_w(&hint, 14.0, fonts.body), l.stack_head.1 + 20.0, 14.0, rgba(color::MUTED, 1.0), fonts.body);
        }
        let mouse = pointer();
        for (i, (slot, rect)) in slots.iter().zip(&l.slots).enumerate() {
            self.draw_mill_slot(slot, *rect, l.cancels[i], mouse, fonts);
        }
    }

    fn draw_mill_slot(&self, slot: &Slot, rect: modal::Rect, cancel: modal::Rect, mouse: (f32, f32), fonts: hud::Fonts) {
        let (x, y, w, h) = rect;
        let (feed, line, bg) = match slot {
            Slot::Free => {
                ui::rounded(x, y, w, h, 10.0, rgba(color::BORDER, 0.6));
                ui::rounded(x + 1.5, y + 1.5, w - 3.0, h - 3.0, 9.0, rgba(color::SURFACE, 1.0));
                centered("frei", x + w / 2.0, y + h / 2.0 + 5.0, 14.0, rgba(color::MUTED, 1.0), fonts.body);
                return;
            }
            Slot::Running { feed, left, .. } => (feed, format!("noch {}", shop::format_clock(*left)), color::SELECTED),
            Slot::Waiting { feed, done_in } => (feed, format!("in {}", shop::format_clock(*done_in)), color::SURFACE_HI),
        };
        ui::rounded(x, y, w, h, 10.0, rgba(bg, 1.0));
        draw_model_icon_sized(&self.catalog, feed, x + 24.0, y + h / 2.0 + 2.0, 0.85);
        let tx = x + 46.0;
        let waiting = matches!(slot, Slot::Waiting { .. });
        let name_room = x + w - tx - if waiting { mill_ui::CANCEL_SIZE + S8 } else { S8 };
        let (name, size) = shop::fit_text(&shop::display_name(feed), name_room, &[15.0, 13.0], |t, s| text_w(t, s, fonts.bold));
        text(&name, tx, y + 24.0, size, rgba(color::TEXT, 1.0), fonts.bold);
        let (line, _) = shop::fit_text(&line, x + w - tx - S8, &[14.0], |t, s| text_w(t, s, fonts.body));
        let fg = if waiting { color::MUTED } else { color::ACCENT };
        text(&line, tx, y + 44.0, 14.0, rgba(fg, 1.0), fonts.body);
        if let Slot::Running { frac, .. } = slot {
            let bar = (x + S8, y + h - 12.0, w - 2.0 * S8, 6.0);
            ui::pill(bar.0, bar.1, bar.2, bar.3, rgba(color::BG, 1.0));
            ui::pill(bar.0, bar.1, (bar.2 * frac).max(bar.3), bar.3, rgba(color::ACCENT, 1.0));
        }
        if waiting {
            let hot = modal::inside(cancel, mouse);
            ui::pill(cancel.0, cancel.1, cancel.2, cancel.3, rgba(if hot { color::HOVER } else { color::SURFACE }, 1.0));
            centered("×", cancel.0 + cancel.2 / 2.0, cancel.1 + 19.0, 20.0, rgba(if hot { color::DANGER } else { color::TEXT }, 1.0), fonts.bold);
        }
    }

    fn draw_mill_order(&self, l: &mill_ui::Layout, view: &GameState, recipe: &FeedRecipe, fonts: hud::Fonts) {
        let mouse = pointer();
        let order = mill_ui::order(view, &self.catalog, recipe, self.mill.qty);
        let label = mill_ui::feed_label(&shop::display_name(&recipe.feed));
        let detail = if order.blocked.is_some() {
            mill_ui::per_batch_note(recipe, shop::display_name)
        } else {
            mill_ui::order_note(&order, self.mill.qty.wanted(order.max), shop::display_name)
        };
        let note = format!("{label}: {detail}");
        let (note, size) = shop::fit_text(&note, l.note.2, &[15.0, 14.0], |t, s| text_w(t, s, fonts.body));
        text(&note, l.note.0, l.note.1 + 18.0, size, rgba(color::TEXT, 1.0), fonts.body);
        for (q, rect) in Qty::ALL.iter().zip(&l.qty) {
            let on = *q == self.mill.qty;
            let hot = modal::inside(*rect, mouse);
            let bg = if on { color::ACCENT } else if hot { color::HOVER } else { color::SURFACE_HI };
            ui::pill(rect.0, rect.1, rect.2, rect.3, rgba(bg, 1.0));
            let fg = if on { color::BG } else { color::TEXT };
            centered(q.label(), rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0 + 6.0, 17.0, rgba(fg, 1.0), fonts.bold);
        }
        draw_button(l.start, &mill_ui::start_label(&order), order.blocked.is_none(), mouse, fonts);
    }

    fn draw_mill_feed(&self, l: &mill_ui::Layout, view: &GameState, fonts: hud::Fonts) {
        let (x, y, w, h) = l.feed;
        ui::rounded(x, y, w, h, 10.0, rgba(color::SURFACE_HI, 1.0));
        let summary = mill_ui::feed_summary(&view.feed, shop::display_name);
        let (summary, size) = shop::fit_text(&summary, w - 2.0 * S16, &[15.0, 14.0], |t, s| text_w(t, s, fonts.body));
        let fg = if view.feed.is_empty() { color::MUTED } else { GREEN };
        text(&summary, x + S16, y + h / 2.0 + 5.0, size, rgba(fg, 1.0), fonts.body);
    }

    /// Hover-Text für Stapelplätze, Rezeptzeilen und den gesperrten Knopf; bleibt immer in der Karte.
    fn draw_mill_tip(&self, l: &mill_ui::Layout, view: &GameState, list: &[FeedRecipe], slots: &[Slot], fonts: hud::Fonts) {
        let mouse = pointer();
        let level = view.level(&self.catalog);
        let slot = l.slots.iter().position(|r| modal::inside(*r, mouse)).map(|i| (l.slots[i], mill_ui::slot_tip(&slots[i], i, shop::display_name)));
        let row = || {
            let i = l.rows.iter().position(|r| modal::inside(*r, mouse))?;
            let recipe = list.get(self.mill.first_row + i)?;
            let max = farm_core::max_batches(view, &self.catalog, recipe);
            Some((l.rows[i], mill_ui::row_tip(recipe, level, max, shop::display_name)))
        };
        let Some((anchor, lines)) = slot.or_else(row).filter(|(_, lines)| !lines.is_empty()) else { return };
        let width = lines.iter().map(|t| text_w(t, TIP_SIZE, fonts.body)).fold(0.0, f32::max) + 2.0 * S16;
        let size = (width, lines.len() as f32 * TIP_LINE_H + S16);
        let (x, y, w, h) = mill_ui::tooltip_rect(anchor, size, l.card);
        ui::rounded(x - 1.0, y - 1.0, w + 2.0, h + 2.0, 11.0, rgba(color::BORDER, 0.9));
        ui::rounded(x, y, w, h, 10.0, rgba(color::SURFACE, 0.98));
        for (i, line) in lines.iter().enumerate() {
            let (line, _) = shop::fit_text(line, w - 2.0 * S16, &[TIP_SIZE], |t, s| text_w(t, s, fonts.body));
            let fg = if i == 0 { color::ACCENT } else { color::TEXT };
            text(&line, x + S16, y + S8 + 15.0 + i as f32 * TIP_LINE_H, TIP_SIZE, rgba(fg, 1.0), fonts.body);
        }
    }
}

/// Index des Mühlenreiters (dessen Zeilen das Fenster wiederverwendet).
fn mill_tab() -> usize {
    TABS.iter().position(|t| matches!(t, Tab::Mill)).unwrap_or(0)
}

/// Blätterknopf mit gezeichnetem Dreieck (keine Schriftzeichen nötig).
fn draw_pager_button(rect: modal::Rect, up: bool, enabled: bool, mouse: (f32, f32)) {
    let hot = enabled && modal::inside(rect, mouse);
    ui::pill(rect.0, rect.1, rect.2, rect.3, rgba(if hot { color::HOVER } else { color::SURFACE_HI }, 1.0));
    let (cx, cy, r) = (rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0, 6.0);
    let fg = rgba(if enabled { color::TEXT } else { color::BORDER }, 1.0);
    let dir = if up { -1.0 } else { 1.0 };
    draw_triangle(vec2(cx - r, cy - dir * r * 0.5), vec2(cx + r, cy - dir * r * 0.5), vec2(cx, cy + dir * r * 0.7), fg);
}
