//! Saatstube im Spiel: Zeichnen und Klicks der drei Reiter (Kreuzen, Sortenbuch, Schau).
//! Zustand, Geometrie und Auswahl-Logik stehen in `seedlab_ui.rs`, die Regeln im Kern.

use super::*;
use crate::modal::{self, centered, draw_button, draw_frame, draw_secondary_button, text, text_w, Rect};
use crate::seedlab_ui::{self, Hit, Side, Tab};
use crate::ui::{color, rgba};
use crate::varieties;
use farm_core::{Genome, Parent};

/// „3 h 20 min“, „12 min“ oder „gleich“.
pub fn wait_label(secs: u64) -> String {
    let minutes = secs.div_ceil(60);
    match minutes {
        0 => "gleich".into(),
        m if m >= 60 => format!("{} h {} min", m / 60, m % 60),
        m => format!("{m} min"),
    }
}

/// Pflanze (optional als Sorte) als kleines Bild, Mitte bei (cx, cy).
pub(crate) fn draw_plant_icon(catalog: &Catalog, base: &str, genome: Option<Genome>, cx: f32, cy: f32, scale: f32) {
    let zoom = 0.36 * scale;
    let iso = Iso::new(TILE_W, TILE_H, (cx, cy - TILE_H / 2.0 * zoom), zoom);
    let kind = catalog.item(base).map_or(ItemKind::Plant, |i| i.kind.clone());
    let model = scene::Model { id: base, kind: &kind, x: 0.5, y: 0.5, w: 1, h: 1, status: PlotStatus::Ready, genome };
    scene::draw_model(&model, &iso, get_time() as f32);
}

/// Kleine Farbtupfer für Haupt- und Zweitfarbe.
fn draw_swatches(g: &Genome, x: f32, y: f32) {
    draw_circle(x, y, 6.0, rgba(scene::hue_rgb(g.hue), 1.0));
    if g.hue2 != g.hue {
        draw_circle(x + 13.0, y, 6.0, rgba(scene::hue_rgb(g.hue2), 1.0));
    }
}

/// Plakette oben rechts: Stern und Zahl der Prachtexemplare.
fn showpiece_badge(r: Rect, count: u32, fonts: hud::Fonts) {
    let n = count.to_string();
    let x = r.0 + r.2 - 8.0 - text_w(&n, 12.0, fonts.bold);
    text(&n, x, r.1 + 18.0, 12.0, rgba(color::ACCENT, 1.0), fonts.bold);
    ui::star(x - 9.0, r.1 + 14.0, 6.0, rgba(color::ACCENT, 1.0));
}

impl Game {
    fn seedlab_layout(&self) -> seedlab_ui::Layout {
        seedlab_ui::layout(modal::card_rect(seedlab_ui::CARD_W, seedlab_ui::CARD_H, (screen_width(), screen_height())))
    }

    /// Einträge der Liste links im aktuellen Reiter.
    fn seedlab_count(&self) -> usize {
        let state = self.backend.state();
        match self.seedlab.tab {
            Tab::Cross => seedlab_ui::candidates(state, &self.catalog).len(),
            Tab::Book => state.seedlab.varieties.len(),
            Tab::Show => seedlab_ui::showable(state).len(),
        }
    }

    /// Mausrad über der Liste blättert.
    pub(crate) fn seedlab_wheel(&mut self, p: (f32, f32)) {
        let wheel = mouse_wheel().1;
        let l = self.seedlab_layout();
        if wheel != 0.0 && modal::inside(l.list, p) {
            let next = self.seedlab.scroll - wheel.signum() * seedlab_ui::ROW_STEP;
            self.seedlab.scroll = seedlab_ui::clamp_scroll(next, self.seedlab_count(), l.list.3);
        }
    }

    /// Tippen beim Umbenennen; `true`, solange die Eingabe offen ist (dann gelten keine Tastenkürzel).
    pub(crate) fn seedlab_typing(&mut self) -> bool {
        let Some(buffer) = self.seedlab.renaming.as_mut() else { return false };
        while let Some(ch) = get_char_pressed() {
            if !ch.is_control() && buffer.chars().count() < farm_core::NAME_MAX {
                buffer.push(ch);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            buffer.pop();
        }
        if is_key_pressed(KeyCode::Escape) {
            self.seedlab.renaming = None;
            return true;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            self.finish_rename();
        }
        true
    }

    fn finish_rename(&mut self) {
        let (Some(name), Some(variety)) = (self.seedlab.renaming.take(), self.seedlab.book_pick) else { return };
        if let Err(e) = self.submit(Command::VarietyRename { variety, name }) {
            self.say(e.to_string());
        }
    }

    pub(crate) fn click_seedlab(&mut self, p: (f32, f32)) {
        let l = self.seedlab_layout();
        let count = self.seedlab_count();
        let hit = seedlab_ui::hit(&l, self.seedlab.tab, count, self.seedlab.scroll, p);
        if self.seedlab.renaming.is_some() && !matches!(hit, Some(Hit::Secondary(0))) {
            self.finish_rename(); // Klick daneben übernimmt den Namen
        }
        if !matches!(hit, Some(Hit::Secondary(2))) {
            self.seedlab.confirm_discard = None;
        }
        let state = self.backend.state().clone();
        match hit {
            None | Some(Hit::Close) => self.modal = None,
            Some(Hit::Tab(tab)) => {
                self.seedlab.tab = tab;
                self.seedlab.scroll = 0.0;
            }
            Some(Hit::Item(i)) => match self.seedlab.tab {
                Tab::Cross => {
                    if let Some(c) = seedlab_ui::candidates(&state, &self.catalog).get(i) {
                        if c.level > state.level(&self.catalog) {
                            self.say(format!("{} ist erst ab Level {} kreuzbar", shop::display_name(&c.base), c.level));
                        } else {
                            self.seedlab.choose(c.parent.clone());
                        }
                    }
                }
                Tab::Book => self.seedlab.book_pick = state.seedlab.varieties.get(i).map(|v| v.id),
                Tab::Show => {
                    if let Some(v) = seedlab_ui::showable(&state).get(i) {
                        self.seedlab.toggle_show_pick(v.id);
                    }
                }
            },
            Some(Hit::Mother) => self.seedlab.side = Side::Mother,
            Some(Hit::Father) => self.seedlab.side = Side::Father,
            Some(Hit::Action) => self.seedlab_action(&state),
            Some(Hit::Secondary(i)) => self.seedlab_secondary(i, &state),
            Some(Hit::Exhibit(i)) => {
                if let Some(&id) = self.seedlab.show_pick.get(i) {
                    self.seedlab.toggle_show_pick(id);
                }
            }
            Some(Hit::Card) => {}
        }
    }

    fn seedlab_action(&mut self, state: &GameState) {
        let result = match self.seedlab.tab {
            Tab::Cross => match (self.seedlab.mother.clone(), self.seedlab.father.clone()) {
                (Some(mother), Some(father)) => self.submit(Command::CrossStart { mother, father }),
                _ => {
                    self.say("Erst Mutter und Vater links auswählen".into());
                    Ok(())
                }
            },
            Tab::Book => {
                let Some(v) = self.seedlab.book_pick.and_then(|id| state.seedlab.variety(id)) else { return };
                self.selected = Some(varieties::select_key(v.id));
                self.modal = None;
                self.say(format!("{} gewählt: auf einen Acker oder auf Wiese klicken, V besät alle leeren Äcker", varieties::full_name(v)));
                Ok(())
            }
            Tab::Show => {
                let entries = self.seedlab.show_pick.clone();
                let result = self.submit(Command::ShowEnter { entries });
                if result.is_ok() {
                    self.seedlab.show_pick.clear();
                }
                result
            }
        };
        if let Err(e) = result {
            self.say(e.to_string());
        }
    }

    /// Zweitknöpfe im Sortenbuch: Umbenennen, Als Mutter, Verwerfen.
    fn seedlab_secondary(&mut self, i: usize, state: &GameState) {
        if self.seedlab.tab != Tab::Book {
            return;
        }
        let Some(v) = self.seedlab.book_pick.and_then(|id| state.seedlab.variety(id)) else { return };
        match i {
            0 if self.seedlab.renaming.is_some() => {
                // „Vorschlag“: der Gärtner schlägt reihum einen Namen vor
                let n = self.seedlab.renaming.as_ref().map_or(0, |s| s.len());
                self.seedlab.renaming = Some(varieties::suggestion(v, n + v.harvested as usize + get_time() as usize));
            }
            0 => self.seedlab.renaming = Some(varieties::short_name(v)),
            1 => {
                self.seedlab.mother = Some(Parent::Variety(v.id));
                self.seedlab.side = Side::Father;
                self.seedlab.tab = Tab::Cross;
                self.seedlab.scroll = 0.0;
            }
            _ if self.seedlab.confirm_discard == Some(v.id) => {
                self.seedlab.confirm_discard = None;
                if let Err(e) = self.submit(Command::VarietyDiscard { variety: v.id }) {
                    self.say(e.to_string());
                }
            }
            _ => {
                self.seedlab.confirm_discard = Some(v.id);
                self.say("Nochmal klicken, um die Sorte zu streichen (gepflanzte Beete wachsen weiter)".into());
            }
        }
    }

    pub(crate) fn draw_seedlab(&mut self, fonts: hud::Fonts) {
        let state = self.backend.state().clone();
        self.seedlab.tidy(&state);
        let l = self.seedlab_layout();
        self.seedlab.scroll = seedlab_ui::clamp_scroll(self.seedlab.scroll, self.seedlab_count(), l.list.3);
        let mouse = pointer();
        let level = state.level(&self.catalog);
        let book = format!("{} von {} Sorten", state.seedlab.varieties.len(), farm_core::BOOK_SIZE);
        draw_frame(l.card, "Saatstube", &format!("Eigene Sorten kreuzen, sammeln und ausstellen · {book}"), mouse, fonts);
        if level < farm_core::SEEDLAB_LEVEL {
            self.draw_seedlab_tabs(&l, mouse, fonts);
            centered(&format!("Die Saatstube öffnet ab Level {}.", farm_core::SEEDLAB_LEVEL), l.card.0 + l.card.2 / 2.0, l.list.1 + 120.0, 22.0, rgba(color::MUTED, 1.0), fonts.bold);
            return;
        }
        let (lx, ly, lw, _) = l.list;
        match self.seedlab.tab {
            Tab::Cross => self.draw_candidates(&state, &l, mouse, fonts),
            Tab::Book => self.draw_book_list(&state, &l, mouse, fonts),
            Tab::Show => self.draw_show_list(&state, &l, mouse, fonts),
        }
        self.draw_seedlab_tabs(&l, mouse, fonts);
        self.draw_list_scrollbar(&l);
        if self.seedlab_count() == 0 {
            let hint = match self.seedlab.tab {
                Tab::Book => "Noch keine Sorten: im Reiter Kreuzen anfangen",
                Tab::Show => "Prachtexemplare entstehen beim Ernten eigener Sorten",
                Tab::Cross => "",
            };
            centered(hint, lx + lw / 2.0, ly + 60.0, 15.0, rgba(color::MUTED, 1.0), fonts.body);
        }
        match self.seedlab.tab {
            Tab::Cross => self.draw_cross_panel(&state, &l, mouse, fonts),
            Tab::Book => self.draw_book_panel(&state, &l, mouse, fonts),
            Tab::Show => self.draw_show_panel(&state, &l, mouse, fonts),
        }
    }

    /// Schmale Bildlaufleiste rechts neben der Liste, wenn nicht alles passt.
    fn draw_list_scrollbar(&self, l: &seedlab_ui::Layout) {
        let total = seedlab_ui::content_h(self.seedlab_count());
        let (lx, ly, lw, lh) = l.list;
        if total <= lh {
            return;
        }
        let thumb = (lh * lh / total).max(30.0);
        let max = (total - lh).max(1.0);
        let y = ly + (self.seedlab.scroll / max).min(1.0) * (lh - thumb);
        ui::rounded(lx + lw + 6.0, ly, 5.0, lh, 2.5, rgba(color::SURFACE_HI, 1.0));
        ui::rounded(lx + lw + 6.0, y, 5.0, thumb, 2.5, rgba(color::BORDER, 1.0));
    }

    fn draw_seedlab_tabs(&self, l: &seedlab_ui::Layout, mouse: (f32, f32), fonts: hud::Fonts) {
        for ((tab, label), r) in seedlab_ui::TABS.iter().zip(&l.tabs) {
            let active = *tab == self.seedlab.tab;
            let hot = modal::inside(*r, mouse);
            ui::pill(r.0, r.1, r.2, r.3, rgba(if active { color::SELECTED } else if hot { color::HOVER } else { color::SURFACE_HI }, 1.0));
            centered(label, r.0 + r.2 / 2.0, r.1 + 24.0, 16.0, rgba(if active { color::ACCENT } else { color::TEXT }, 1.0), fonts.bold);
        }
    }

    fn cell_frame(&self, r: Rect, selected: bool, hot: bool) {
        if selected {
            ui::rounded(r.0 - 2.0, r.1 - 2.0, r.2 + 4.0, r.3 + 4.0, 14.0, rgba(color::ACCENT, 1.0));
        }
        ui::rounded(r.0, r.1, r.2, r.3, 12.0, rgba(if selected { color::SELECTED } else if hot { color::HOVER } else { color::SURFACE_HI }, 1.0));
    }

    fn cell_name(&self, name: &str, r: Rect, y: f32, c: (f32, f32, f32), fonts: hud::Fonts) {
        let (fit, size) = shop::fit_text(name, r.2 - 12.0, &[13.0, 12.0, 11.0], |t, s| text_w(t, s, fonts.body));
        centered(&fit, r.0 + r.2 / 2.0, y, size, rgba(c, 1.0), fonts.body);
    }

    fn draw_candidates(&self, state: &GameState, l: &seedlab_ui::Layout, mouse: (f32, f32), fonts: hud::Fonts) {
        let level = state.level(&self.catalog);
        for (i, c) in seedlab_ui::candidates(state, &self.catalog).iter().enumerate() {
            let r = seedlab_ui::cell(l, i, self.seedlab.scroll);
            if !seedlab_ui::visible(l, r) {
                continue;
            }
            let chosen = self.seedlab.mother.as_ref() == Some(&c.parent) || self.seedlab.father.as_ref() == Some(&c.parent);
            self.cell_frame(r, chosen, modal::inside(r, mouse) && modal::inside(l.list, mouse));
            let locked = c.level > level;
            draw_plant_icon(&self.catalog, &c.base, c.genome, r.0 + r.2 / 2.0, r.1 + 52.0, 1.5);
            let name = match &c.parent {
                Parent::Variety(id) => state.seedlab.variety(*id).map_or_else(String::new, varieties::short_name),
                Parent::Plant(id) => shop::display_name(id),
            };
            let tone = if locked { color::MUTED } else { color::TEXT };
            self.cell_name(&name, r, r.1 + r.3 - 10.0, tone, fonts);
            let badge = if locked { format!("Lv {}", c.level) } else if c.genome.is_some() { format!("Gen {}", c.generation) } else { String::new() };
            if !badge.is_empty() {
                text(&badge, r.0 + 8.0, r.1 + 18.0, 12.0, rgba(if locked { color::ACCENT } else { color::MUTED }, 1.0), fonts.bold);
            }
            if c.genome.is_some() {
                ui::star(r.0 + r.2 - 14.0, r.1 + 14.0, 6.0, rgba(color::ACCENT, 1.0));
            }
        }
    }

    /// Großes Elternfeld (Mutter oder Vater).
    #[allow(clippy::too_many_arguments)]
    fn draw_parent_slot(&self, state: &GameState, r: Rect, label: &str, parent: Option<&Parent>, active: bool, mouse: (f32, f32), fonts: hud::Fonts) {
        if active {
            ui::rounded(r.0 - 2.0, r.1 - 2.0, r.2 + 4.0, r.3 + 4.0, 16.0, rgba(color::ACCENT, 1.0));
        }
        ui::rounded(r.0, r.1, r.2, r.3, 14.0, rgba(if modal::inside(r, mouse) { color::HOVER } else { color::SURFACE_HI }, 1.0));
        text(label, r.0 + 12.0, r.1 + 22.0, 14.0, rgba(if active { color::ACCENT } else { color::MUTED }, 1.0), fonts.bold);
        match parent.and_then(|p| seedlab_ui::parent_look(state, p).map(|look| (p, look))) {
            Some((p, (base, genome, _))) => {
                draw_plant_icon(&self.catalog, &base, genome, r.0 + r.2 / 2.0, r.1 + 92.0, 2.4);
                let name = match p {
                    Parent::Variety(id) => state.seedlab.variety(*id).map_or_else(String::new, varieties::full_name),
                    Parent::Plant(id) => shop::display_name(id),
                };
                self.cell_name(&name, r, r.1 + r.3 - 12.0, color::TEXT, fonts);
            }
            None => {
                centered("?", r.0 + r.2 / 2.0, r.1 + 90.0, 44.0, rgba(color::BORDER, 1.0), fonts.bold);
                centered(if active { "links wählen" } else { "hier klicken" }, r.0 + r.2 / 2.0, r.1 + r.3 - 12.0, 13.0, rgba(color::MUTED, 1.0), fonts.body);
            }
        }
    }

    fn draw_cross_panel(&self, state: &GameState, l: &seedlab_ui::Layout, mouse: (f32, f32), fonts: hud::Fonts) {
        let w = &self.seedlab;
        self.draw_parent_slot(state, l.mother, "MUTTER (Pflanze)", w.mother.as_ref(), w.side == Side::Mother, mouse, fonts);
        self.draw_parent_slot(state, l.father, "VATER (Farbe)", w.father.as_ref(), w.side == Side::Father, mouse, fonts);
        let mid = l.panel.0 + l.panel.2 / 2.0;
        centered("×", mid, l.mother.1 + 86.0, 34.0, rgba(color::MUTED, 1.0), fonts.bold);
        let mut y = l.mother.1 + l.mother.3 + 30.0;
        let now = self.now();
        let level = state.level(&self.catalog);
        let (label, enabled) = match (&w.mother, &w.father) {
            (Some(m), Some(f)) => match farm_core::quote(state, &self.catalog, m, f) {
                Ok(q) => {
                    let wares: Vec<String> = q.wares.iter().map(|(id, n)| {
                        let have = state.inventory.get(id).copied().unwrap_or(0);
                        format!("{n}× {} ({have} da)", shop::display_name(id))
                    }).collect();
                    let coins = if q.gift { "geschenkt".to_string() } else { money(q.coins_centi) };
                    for line in [format!("Einsatz: {}", wares.join(", ")), format!("Münzen: {coins} · Dauer: {}", wait_label(u64::from(q.seconds))), format!("Ergebnis: Generation {}, wächst wie die Mutter", q.generation)] {
                        let (fit, size) = shop::fit_text(&line, l.panel.2, &[15.0, 14.0, 13.0], |t, s| text_w(t, s, fonts.body));
                        text(&fit, l.panel.0, y, size, rgba(color::TEXT, 1.0), fonts.body);
                        y += 24.0;
                    }
                    let free = state.seedlab.jobs.len() < farm_core::cross_slots(level);
                    (if free { "Kreuzen".to_string() } else { "Alle Plätze belegt".to_string() }, free)
                }
                Err(e) => (e.to_string(), false),
            },
            _ => ("Erst Mutter und Vater wählen".to_string(), false),
        };
        // laufende Kreuzungen
        y += 8.0;
        let slots = farm_core::cross_slots(level);
        text(&format!("Kreuzungsplätze: {} von {slots} belegt", state.seedlab.jobs.len()), l.panel.0, y, 14.0, rgba(color::MUTED, 1.0), fonts.bold);
        y += 12.0;
        for job in &state.seedlab.jobs {
            let left = job.ready_at().saturating_sub(now);
            let frac = 1.0 - left as f32 / job.seconds.max(1) as f32;
            ui::rounded(l.panel.0, y, l.panel.2, 26.0, 8.0, rgba(color::SURFACE, 1.0));
            ui::rounded(l.panel.0, y, l.panel.2 * frac.clamp(0.02, 1.0), 26.0, 8.0, rgba(color::BRAND, 1.0));
            let name = |p: &Parent| match p {
                Parent::Plant(id) => shop::display_name(id),
                Parent::Variety(id) => state.seedlab.variety(*id).map_or_else(|| "Sorte".into(), varieties::short_name),
            };
            text(&format!("{} × {}", name(&job.mother), name(&job.father)), l.panel.0 + 10.0, y + 18.0, 13.0, rgba(color::TEXT, 1.0), fonts.body);
            let clock = wait_label(left);
            text(&clock, l.panel.0 + l.panel.2 - 10.0 - text_w(&clock, 13.0, fonts.bold), y + 18.0, 13.0, rgba(color::ON_BRAND, 1.0), fonts.bold);
            y += 32.0;
        }
        draw_button(l.action, &label, enabled, mouse, fonts);
    }

    fn draw_book_list(&self, state: &GameState, l: &seedlab_ui::Layout, mouse: (f32, f32), fonts: hud::Fonts) {
        for (i, v) in state.seedlab.varieties.iter().enumerate() {
            let r = seedlab_ui::cell(l, i, self.seedlab.scroll);
            if !seedlab_ui::visible(l, r) {
                continue;
            }
            self.cell_frame(r, self.seedlab.book_pick == Some(v.id), modal::inside(r, mouse) && modal::inside(l.list, mouse));
            draw_plant_icon(&self.catalog, &v.base, Some(v.genome), r.0 + r.2 / 2.0, r.1 + 52.0, 1.5);
            self.cell_name(&varieties::short_name(v), r, r.1 + r.3 - 10.0, color::TEXT, fonts);
            text(&format!("Gen {}", v.generation), r.0 + 8.0, r.1 + 18.0, 12.0, rgba(color::MUTED, 1.0), fonts.bold);
            if v.showpieces > 0 {
                showpiece_badge(r, v.showpieces, fonts);
            }
        }
    }

    fn draw_book_panel(&self, state: &GameState, l: &seedlab_ui::Layout, mouse: (f32, f32), fonts: hud::Fonts) {
        let Some(v) = self.seedlab.book_pick.and_then(|id| state.seedlab.variety(id)) else {
            centered("Links eine Sorte wählen", l.panel.0 + l.panel.2 / 2.0, l.panel.1 + 60.0, 16.0, rgba(color::MUTED, 1.0), fonts.body);
            return;
        };
        let (px, py, pw, _) = l.panel;
        ui::rounded(px, py, pw, 190.0, 14.0, rgba(color::SURFACE_HI, 1.0));
        draw_plant_icon(&self.catalog, &v.base, Some(v.genome), px + 110.0, py + 130.0, 3.4);
        let tx = px + 220.0;
        match &self.seedlab.renaming {
            Some(buffer) => {
                ui::rounded(tx - 6.0, py + 14.0, pw - 220.0, 34.0, 8.0, rgba(color::ACCENT, 1.0));
                ui::rounded(tx - 4.0, py + 16.0, pw - 224.0, 30.0, 7.0, rgba(color::SURFACE, 1.0));
                let blink = if (get_time() * 1.6) as i64 % 2 == 0 { "|" } else { "" };
                text(&format!("{buffer}{blink}"), tx + 4.0, py + 37.0, 18.0, rgba(color::TEXT, 1.0), fonts.bold);
                text("Enter übernimmt, Esc bricht ab, leer = automatischer Name", tx, py + 64.0, 12.0, rgba(color::MUTED, 1.0), fonts.body);
            }
            None => {
                let (fit, size) = shop::fit_text(&varieties::short_name(v), pw - 230.0, &[24.0, 20.0, 17.0], |t, s| text_w(t, s, fonts.bold));
                text(&fit, tx, py + 38.0, size, rgba(color::ACCENT, 1.0), fonts.bold);
                text(&shop::display_name(&v.base), tx, py + 62.0, 15.0, rgba(color::MUTED, 1.0), fonts.body);
            }
        }
        draw_swatches(&v.genome, tx + 6.0, py + 88.0);
        let lines = [
            varieties::traits_line(&v.genome),
            format!("Generation {}", v.generation),
            format!("{} geerntet · {} Prachtexemplare", v.harvested, v.showpieces),
            format!("Schleifen: {} Gold, {} Silber, {} Bronze", v.medals[2], v.medals[1], v.medals[0]),
        ];
        for (i, line) in lines.iter().enumerate() {
            let (fit, size) = shop::fit_text(line, pw - 230.0, &[14.0, 13.0, 12.0], |t, s| text_w(t, s, fonts.body));
            text(&fit, tx, py + 112.0 + i as f32 * 20.0, size, rgba(color::TEXT, 1.0), fonts.body);
        }
        let rename = if self.seedlab.renaming.is_some() { "Vorschlag" } else { "Umbenennen" };
        let discard = if self.seedlab.confirm_discard == Some(v.id) { "Wirklich?" } else { "Verwerfen" };
        for (r, label) in l.secondary.iter().zip([rename, "Als Mutter", discard]) {
            draw_secondary_button(*r, label, true, mouse, fonts);
        }
        draw_button(l.action, "Pflanzen", true, mouse, fonts);
    }

    fn draw_show_list(&self, state: &GameState, l: &seedlab_ui::Layout, mouse: (f32, f32), fonts: hud::Fonts) {
        for (i, v) in seedlab_ui::showable(state).iter().enumerate() {
            let r = seedlab_ui::cell(l, i, self.seedlab.scroll);
            if !seedlab_ui::visible(l, r) {
                continue;
            }
            self.cell_frame(r, self.seedlab.show_pick.contains(&v.id), modal::inside(r, mouse) && modal::inside(l.list, mouse));
            draw_plant_icon(&self.catalog, &v.base, Some(v.genome), r.0 + r.2 / 2.0, r.1 + 52.0, 1.5);
            self.cell_name(&varieties::short_name(v), r, r.1 + r.3 - 10.0, color::TEXT, fonts);
            showpiece_badge(r, v.showpieces, fonts);
        }
    }

    fn draw_show_panel(&self, state: &GameState, l: &seedlab_ui::Layout, mouse: (f32, f32), fonts: hud::Fonts) {
        let (px, py, pw, _) = l.panel;
        let level = state.level(&self.catalog);
        let show = &state.seedlab.show;
        let theme = farm_core::next_theme(show, level);
        let wait = farm_core::wait_secs(show, self.now());
        // Plakat mit dem Thema
        ui::rounded(px, py, pw, 80.0, 14.0, rgba((0.34, 0.22, 0.12), 1.0));
        ui::rounded(px + 4.0, py + 4.0, pw - 8.0, 72.0, 11.0, rgba((0.93, 0.86, 0.70), 1.0));
        centered(&format!("Thema: {}", theme.label()), px + pw / 2.0, py + 34.0, 22.0, rgba((0.30, 0.16, 0.08), 1.0), fonts.bold);
        centered(&format!("Die Jury sucht {}", theme.hint()), px + pw / 2.0, py + 58.0, 14.0, rgba((0.36, 0.24, 0.14), 1.0), fonts.body);
        for (i, r) in l.exhibits.iter().enumerate() {
            ui::rounded(r.0, r.1, r.2, r.3, 12.0, rgba(if modal::inside(*r, mouse) { color::HOVER } else { color::SURFACE_HI }, 1.0));
            match self.seedlab.show_pick.get(i).and_then(|id| state.seedlab.variety(*id)) {
                Some(v) => {
                    draw_plant_icon(&self.catalog, &v.base, Some(v.genome), r.0 + r.2 / 2.0, r.1 + 70.0, 2.0);
                    self.cell_name(&varieties::short_name(v), *r, r.1 + r.3 - 10.0, color::TEXT, fonts);
                }
                None => centered(&format!("Platz {}", i + 1), r.0 + r.2 / 2.0, r.1 + r.3 / 2.0 + 6.0, 15.0, rgba(color::BORDER, 1.0), fonts.bold),
            }
        }
        let mut y = l.exhibits[0].1 + l.exhibits[0].3 + 26.0;
        // Ergebnis der letzten Schau mit Jury
        if let Some(last) = &show.last {
            let medal = last.medal.map_or("keine Schleife", |m| ["Bronze", "Silber", "Gold"][usize::from(m).min(2)]);
            text(&format!("Letzte Schau „{}“: {} Punkte · {medal}", last.theme.label(), last.score), px, y, 15.0, rgba(color::ACCENT, 1.0), fonts.bold);
            if let Some(m) = last.medal {
                let ribbon = [(0.72, 0.45, 0.24), (0.78, 0.80, 0.84), (0.95, 0.76, 0.24)][usize::from(m).min(2)];
                draw_circle(px + pw - 16.0, y - 6.0, 11.0, rgba(ribbon, 1.0));
                draw_triangle(vec2(px + pw - 24.0, y + 2.0), vec2(px + pw - 18.0, y + 2.0), vec2(px + pw - 26.0, y + 18.0), rgba(ribbon, 1.0));
                draw_triangle(vec2(px + pw - 14.0, y + 2.0), vec2(px + pw - 8.0, y + 2.0), vec2(px + pw - 6.0, y + 18.0), rgba(ribbon, 1.0));
            }
            y += 22.0;
            for role in varieties::JURY {
                let who = self.people.folk().agents().iter().find(|a| a.role == role).map_or_else(|| role.label().to_string(), |a| a.name.clone());
                let line = format!("{who}: {}", varieties::jury_line(role, last.theme, last.score, last.medal));
                let (fit, size) = shop::fit_text(&line, pw, &[13.0, 12.0, 11.0], |t, s| text_w(t, s, fonts.body));
                text(&fit, px, y, size, rgba(color::TEXT, 1.0), fonts.body);
                y += 19.0;
            }
        }
        let m = show.medals;
        text(&format!("Vitrine: {} Gold · {} Silber · {} Bronze", m[2], m[1], m[0]), px, l.action.1 - 14.0, 14.0, rgba(color::MUTED, 1.0), fonts.bold);
        let (label, enabled) = if wait > 0 {
            (format!("Nächste Schau in {}", wait_label(wait)), false)
        } else if self.seedlab.show_pick.is_empty() {
            ("Links bis zu drei Sorten wählen".to_string(), false)
        } else {
            (format!("Ausstellen · Startgeld {}", money(farm_core::SHOW_FEE_CENTI)), true)
        };
        draw_button(l.action, &label, enabled, mouse, fonts);
    }
}
