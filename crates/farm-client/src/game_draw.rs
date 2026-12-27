//! Zeichnen im Spiel: Garten, Seitenleiste, Gartenleiste, Hinweiskarte und Kopfleiste.

use super::*;
use crate::ui::{S16, S8};

impl Game {
    pub(crate) fn draw_garden(&mut self, font: Option<&Font>) {
        let top = HUD_H + BAR_H;
        let area = (0.0, top, self.panel_x(), screen_height() - FOOTER_H - top);
        let layout_index = self.backend.state().garden.layout;
        let catalog = self.catalog.clone();
        let layout = &catalog.garden_layouts()[layout_index];
        let scene = self.scenery.ensure(layout_index, layout);
        if self.fitted_layout != Some(layout_index) {
            let view = scene::fit_view(scene.board, area, (TILE_W, TILE_H));
            self.iso.pivot = view.pivot; // Drehpunkt sofort: er ist Rechnung, kein Bild
            let (origin, zoom) = match demo::zoom_override() {
                Some(factor) => {
                    let center = (area.0 + area.2 / 2.0, area.1 + area.3 / 2.0);
                    (iso::scale_around(view.origin, center, factor), view.zoom * factor)
                }
                None => (view.origin, view.zoom),
            };
            self.cam.fit_to(origin, zoom); // erste Ansicht sofort, Gartenwechsel fliegen herein
            self.fitted_layout = Some(layout_index);
        }
        // Drehung: weich auf den Zielwinkel zu (bei reduzierter Bewegung sofort)
        self.target_angle = iso::wrap_angle(self.target_angle);
        let step = ROTATE_SPEED * get_frame_time();
        self.iso.angle = if self.reduced_motion { self.target_angle } else { iso::approach_angle(self.iso.angle, self.target_angle, step) };
        if let Some(angle) = demo::record_angle() {
            // Aufnahme: Drehung folgt genau dem Verlauf, ohne Nachziehen
            self.target_angle = angle;
            self.iso.angle = angle;
        }
        // Kamera: dem Ziel folgen, Zoom nachziehen und ein Rütteln abbauen (setzt Ursprung und Zoom)
        let time = get_time() as f32;
        self.cam.update(&mut self.iso, self.reduced_motion, get_frame_time(), time);
        if let Some(agent) = demo::follow().and_then(|name| self.people.folk().agents().iter().find(|a| a.name == name)) {
            self.iso.zoom = demo::zoom_override().unwrap_or(3.0);
            self.iso.origin = (0.0, 0.0);
            let (x, y) = self.iso.to_screen(agent.pos.0, agent.pos.1);
            self.iso.origin = (screen_width() * 0.5 - x, screen_height() * 0.6 - y);
        }
        scene::draw_world(time); // Himmel, Ferne und Boden statt der schwarzen Leere
        scene::draw_base(&scene, &self.iso, time);
        let (mx, my) = pointer();
        let hovered_cell = if mx < self.panel_x() { self.iso.from_screen(mx, my) } else { (-1, -1) };
        let owned = self.backend.state().garden.zones;
        let next_zone = owned.saturating_add(1);
        for (y, row) in layout.rows().iter().enumerate() {
            for x in 0..row.len() {
                if !layout.is_buildable(x, y) {
                    continue;
                }
                let zone = layout.zone(x, y);
                let shade = if (x + y) % 2 == 0 { 0.55 } else { 0.52 };
                // Halbtransparent, damit der Rasen der Platte durchscheint.
                let color = if (x as i32, y as i32) == hovered_cell {
                    if zone > owned { Color::new(0.75, 0.62, 0.25, 0.6) } else { Color::new(0.85, 1.0, 0.55, 0.45) }
                } else if zone > owned {
                    // gesperrt: dunkel abgedeckt; die nächste kaufbare Zone ist goldbraun getönt
                    if zone == next_zone { Color::new(0.45, 0.32, 0.08, 0.62) } else { Color::new(0.04, 0.05, 0.03, 0.62) }
                } else {
                    Color::new(1.0, 1.0, 0.85, shade * 0.30) // bespielbar: hellere Rasenfläche
                };
                fill_cell(&self.iso.cell_quad(x, y), color);
            }
        }

        self.draw_zone_labels(layout, owned, font);
        self.draw_placement_preview(hovered_cell);

        let now = self.now();
        let plots = self.backend.state().garden.plots.clone();
        self.scenery.update(layout_index, get_frame_time());
        let objects = people::objects_from_state(self.backend.state(), &catalog, now);
        self.people.sync(layout_index, &scene, &objects);
        self.people.set_today((unix_secs() / 86_400) as u32);
        if let Some(train) = self.scenery.train_info(layout_index) {
            self.people.update(get_frame_time(), train);
        }
        scene::set_empty_bins(self.people.empty_bins());
        scene::draw_footpaths(self.people.folk().footpaths(), &self.iso);
        let mut figures = self.people.folk().agents().to_vec();
        figures.extend(self.helper_figure());
        let scene_items = scene::scene_items(&scene, self.scenery.cars(layout_index, &self.freight_goods()), figures);
        // Spielobjekte, Landschaft und Denkmal gemeinsam von hinten nach vorn malen.
        enum Draw {
            Plot(usize),
            Scene(usize),
            Monument,
        }
        let mut order: Vec<(f32, Draw)> = Vec::with_capacity(plots.len() + scene_items.len() + 1);
        for (i, plot) in plots.iter().enumerate() {
            let (w, h) = catalog.item(&plot.item).map_or((1, 1), |it| it.footprint());
            order.push((self.iso.depth(plot.x as f32 + w as f32 / 2.0, plot.y as f32 + h as f32 / 2.0), Draw::Plot(i)));
        }
        for (i, item) in scene_items.iter().enumerate() {
            let (px, py) = item.pos();
            order.push((self.iso.depth(px, py), Draw::Scene(i)));
        }
        let monument = self.monument_variety();
        if let (Some(_), Some((mx, my, _))) = (&monument, scene::monument_spot(&scene)) {
            order.push((self.iso.depth(mx, my), Draw::Monument));
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, what) in order {
            match what {
                Draw::Plot(i) => self.draw_plot(&plots[i], now),
                Draw::Scene(i) => scene::draw_item(&scene_items[i], &scene, &self.iso, time),
                Draw::Monument => {
                    if let Some((base, genome)) = &monument {
                        scene::draw_monument(&scene, base, genome, &self.iso, time);
                    }
                }
            }
        }
        scene::draw_ambient(&scene, &self.iso, time);
        scene::draw_rays(&self.iso, scene.board, time); // Sonnenstrahlen über allem im Garten
        self.particles.update(get_frame_time().min(0.1));
        self.particles.draw(&self.iso);
        let thinking = self.talk_open.filter(|id| self.people.talk().thinking(*id));
        if let Some(agent) = self.talk_open.and_then(|id| self.people.folk().agent(id)) {
            people_ui::draw_talk_ring(agent, &self.iso, time);
        }
        people_ui::draw_bubbles(self.people.folk(), &self.iso, font, thinking);
        self.draw_helper_note(font);
        if let Some(agent) = thinking.and_then(|id| self.people.folk().agent(id)) {
            people_ui::draw_thinking(agent, &self.iso, time);
        }
    }

    /// Ein Spielobjekt (Pflanze, Baum, Tier, Deko) samt Status-Symbolen.
    pub(crate) fn draw_plot(&mut self, plot: &farm_core::Plot, now: u64) {
        let z = self.iso.zoom;
        let (hw, hh) = (TILE_W / 2.0 * z, TILE_H / 2.0 * z);
        let catalog = self.catalog.clone();
        let Some(item) = catalog.item(&plot.item) else { return };
        let (w, h) = item.footprint();
        let (cx, cy) = self.iso.to_screen(plot.x as f32 + w as f32 / 2.0, plot.y as f32 + h as f32 / 2.0);
        let status = PlotStatus::of(plot, item, now);
        let genome = plot.variety.and_then(|id| self.backend.state().seedlab.variety(id)).map(|v| v.genome);
        let model = scene::Model { id: &item.id, kind: &item.kind, x: plot.x as f32 + w as f32 / 2.0, y: plot.y as f32 + h as f32 / 2.0, w: w as u8, h: h as u8, status, genome };
        let time = get_time() as f32;
        let ready = status == PlotStatus::Ready && item.is_harvestable();
        if ready {
            plot_marks::draw_ready_glow(cx, cy, hw * w as f32, hh * h as f32, time);
        }
        scene::draw_model(&model, &self.iso, time);
        if plot.dirty {
            plot_marks::draw_mound(cx + hw * 0.55, cy + hh * 0.35, z);
        }
        if plot.fertilized {
            plot_marks::draw_sprout(cx - hw * 0.55, cy + hh * 0.35, z);
        }
        if plot.watered {
            plot_marks::draw_droplet(cx, cy + hh * 0.5, z);
        }
        if status == PlotStatus::Hungry {
            plot_marks::draw_hungry(cx, cy, hh, z, time);
        }
        if ready {
            let seed = u32::from(plot.x) * 31 + u32::from(plot.y) * 17;
            plot_marks::draw_ready_marks(plot_marks::Tile { cx, cy, hw, hh, z }, time, seed, w * h > 1);
        }
    }

    /// Zonennummern auf gesperrten Zonen; die nächste kaufbare zeigt zusätzlich den Preis.
    pub(crate) fn draw_zone_labels(&self, layout: &farm_core::GardenLayout, owned: u8, font: Option<&Font>) {
        let font_size = (22.0 * self.iso.zoom).clamp(12.0, 44.0);
        for zone in owned.saturating_add(1)..=layout.zone_count() {
            let cells: Vec<(usize, usize)> = (0..22)
                .flat_map(|y| (0..22).map(move |x| (x, y)))
                .filter(|&(x, y)| layout.zone(x, y) == zone)
                .collect();
            if cells.is_empty() {
                continue;
            }
            let n = cells.len() as f32;
            let gx = cells.iter().map(|c| c.0 as f32 + 0.5).sum::<f32>() / n;
            let gy = cells.iter().map(|c| c.1 as f32 + 0.5).sum::<f32>() / n;
            let (px, py) = self.iso.to_screen(gx, gy);
            let label = if zone == owned + 1 {
                format!("Zone {zone}: {}", money(zone_price_centi(zone)))
            } else {
                zone.to_string()
            };
            let color = if zone == owned + 1 { GOLD } else { Color::new(0.7, 0.7, 0.6, 0.8) };
            let width = measure_text(&label, font, font_size as u16, 1.0).width;
            text(&label, px - width / 2.0, py, font_size, color, font);
        }
    }

    /// Zeigt die Fläche des gewählten Items unter der Maus: grün = passt, rot = geht nicht.
    /// Über bereits belegten Feldern bleibt sie aus, dort wird geerntet oder gefüttert.
    /// Anzeigename der Auswahl (Item oder eigene Sorte); „–“ ohne Auswahl.
    pub(crate) fn selected_label(&self) -> String {
        let state = self.backend.state();
        match (varieties::selected_variety(self.selected.as_deref()), self.selected.as_deref()) {
            (Some(id), _) => state.seedlab.variety(id).map_or_else(|| "Sorte fehlt".to_string(), varieties::short_name),
            (None, Some(id)) => shop::display_name(id),
            (None, None) => "–".to_string(),
        }
    }

    pub(crate) fn draw_placement_preview(&self, hovered: (i32, i32)) {
        let state = self.backend.state();
        let base = varieties::selected_variety(self.selected.as_deref()).and_then(|id| state.seedlab.variety(id)).map(|v| v.base.clone());
        let Some(id) = base.as_deref().or(self.selected.as_deref()) else { return };
        if !matches!(TABS[self.tab], Tab::Seeds | Tab::Trees | Tab::Animals | Tab::Deco) || hovered.0 < 0 || hovered.1 < 0 || hovered.0 > 255 || hovered.1 > 255 {
            return;
        }
        let Some(item) = self.catalog.item(id) else { return };
        let (x, y) = (hovered.0 as u8, hovered.1 as u8);
        let color = match can_place(self.backend.state(), &self.catalog, id, x, y) {
            Ok(()) => Color::new(0.2, 0.9, 0.3, 0.45),
            Err(ActionError::Occupied) => return,
            Err(_) => Color::new(0.9, 0.2, 0.2, 0.45),
        };
        let (w, h) = item.footprint();
        for dy in 0..h as usize {
            for dx in 0..w as usize {
                fill_cell(&self.iso.cell_quad(x as usize + dx, y as usize + dy), color);
            }
        }
    }

    /// Info zum Objekt unter der Maus: Name, Status, Restzeit, Ertrag.
    pub(crate) fn draw_tooltip(&self, font: Option<&Font>) {
        let (mx, my) = pointer();
        if mx >= self.panel_x() || my <= HUD_H + BAR_H || my >= screen_height() - FOOTER_H {
            return;
        }
        if let Some(agent) = people_ui::agent_under(self.people.folk(), &self.iso, (mx, my)) {
            let bounds = (0.0, HUD_H + BAR_H, self.panel_x(), screen_height() - FOOTER_H - HUD_H - BAR_H);
            let count = self.people.deposit();
            let extra = (agent.role == farm_folk::agent::Role::Collector).then(|| format!("Pfand gefunden: {} ({} Flaschen, {} Dosen)", count.total(), count.bottles, count.cans));
            people_ui::draw_hover(&agent, extra, &self.iso, (mx, my), bounds, font);
            return;
        }
        let (gx, gy) = self.iso.from_screen(mx, my);
        if !(0..=255).contains(&gx) || !(0..=255).contains(&gy) {
            return;
        }
        let state = self.backend.state();
        let Some(plot) = state.plot_at(&self.catalog, gx as u8, gy as u8) else { return };
        let Some(item) = self.catalog.item(&plot.item) else { return };
        let now = self.now();
        let status = match PlotStatus::of(plot, item, now) {
            PlotStatus::Hungry => {
                let stock = state.feed.get(&item.feed).copied().unwrap_or(0);
                format!("Hungrig: {}-Futter ({stock} im Lager)", shop::display_name(&item.feed))
            }
            PlotStatus::Growing { percent } => {
                let left = PlotStatus::remaining_secs(plot, item, now).unwrap_or(0);
                format!("Wächst: noch {} ({percent} %)", shop::format_clock(left))
            }
            PlotStatus::Ready if item.is_harvestable() => "Reif: Klick zum Ernten".to_string(),
            PlotStatus::Ready if item.kind == ItemKind::Field => "Leer: Saat wählen und klicken (V: alle Äcker)".to_string(),
            PlotStatus::Ready => "Deko".to_string(),
        };
        let variety = plot.variety.and_then(|id| state.seedlab.variety(id));
        let title = variety.map_or_else(|| shop::display_name(&item.id).to_string(), varieties::full_name);
        let mut lines = vec![title, status];
        if let Some(v) = variety {
            lines.push(format!("Sorte, Generation {}: {}", v.generation, varieties::traits_line(&v.genome)));
        }
        if item.is_harvestable() {
            let product = if item.revenue_item.is_empty() { item.id.as_str() } else { item.revenue_item.as_str() };
            lines.push(format!("Ertrag: {}x {}, +{} XP", item.revenue.round(), names::ware_name(product), money(harvest_xp_centi(item, state.level(&self.catalog)))));
        }
        if plot.dirty {
            lines.push("Mist liegt: C zum Ausmisten".to_string());
        }
        if plot.fertilized {
            lines.push("gedüngt (-5 % Zeit)".to_string());
        }
        // Gestaltung wie die übrigen Karten: abgerundet, warme Fläche, Titel in Bernstein, Rest hell
        let size = 16.0;
        let line_h = 22.0;
        let width = lines.iter().map(|l| measure_text(l, font, size as u16, 1.0).width).fold(0.0, f32::max) + 2.0 * S16;
        let height = lines.len() as f32 * line_h + S16;
        let x = (mx + 18.0).min(self.panel_x() - width - S8).max(S8);
        let y = (my + 18.0).min(screen_height() - FOOTER_H - height - S8).max(HUD_H + BAR_H + S8);
        ui::rounded(x - 1.0, y - 1.0, width + 2.0, height + 2.0, 11.0, ui::rgba(ui::color::BORDER, 0.9));
        ui::rounded(x, y, width, height, 10.0, ui::rgba(ui::color::SURFACE, 0.97));
        for (i, line) in lines.iter().enumerate() {
            let color = if i == 0 { ui::color::ACCENT } else { ui::color::TEXT };
            text(line, x + S16, y + S8 + 16.0 + i as f32 * line_h, size, ui::rgba(color, 1.0), font);
        }
    }

    pub(crate) fn hud_model(&self) -> hud::HudModel {
        let state = self.backend.state();
        let now = self.now();
        let xp = state.xp_centi / 100;
        let (low, high) = self.catalog.level_span(xp);
        let (xp_frac, xp_text) = match high {
            Some(high) => (xp.saturating_sub(low) as f32 / (high - low).max(1) as f32, format!("{} / {} XP", hud::format_int(xp), hud::format_int(high))),
            None => (1.0, "höchstes Level".to_string()),
        };
        let (view, _) = state.settle(&self.catalog, now);
        let mill = match view.mill.queue.first().and_then(|id| self.catalog.feed_recipe(*id)) {
            Some(r) => {
                let left = (view.mill.started_at + u64::from(r.seconds)).saturating_sub(now);
                let waiting = view.mill.queue.len() - 1;
                let extra = if waiting > 0 { format!(" +{waiting}") } else { String::new() };
                format!("{} · {}{extra}", shop::display_name(&r.feed), shop::format_clock(left))
            }
            None => "frei".to_string(),
        };
        let breeding = match &view.breeding {
            Some(job) => {
                let end = job.started_at + u64::from(self.catalog.breeding_rules().seconds);
                format!("{} · {}", shop::display_name(&job.child), shop::format_clock(end.saturating_sub(now)))
            }
            None => "frei".to_string(),
        };
        let feed_total: u32 = view.feed.values().sum();
        let mut chips = vec![
            hud::Chip { label: "Gewählt".into(), value: self.selected_label(), warn: false, priority: 0 },
            hud::Chip { label: "Mühle".into(), value: mill, warn: false, priority: 3 },
            hud::Chip { label: "Zucht".into(), value: breeding, warn: false, priority: 4 },
            hud::Chip { label: "Futter".into(), value: if feed_total == 0 { "keins".into() } else { feed_total.to_string() }, warn: feed_total == 0, priority: if feed_total == 0 { 1 } else { 5 } },
            hud::Chip { label: "Lager".into(), value: format!("{} Posten", state.inventory.len()), warn: false, priority: 2 },
        ];
        if state.level(&self.catalog) >= farm_core::SEEDLAB_LEVEL {
            let next = view.seedlab.jobs.iter().map(|j| j.ready_at().saturating_sub(now)).min();
            let show_ready = farm_core::wait_secs(&view.seedlab.show, now) == 0 && view.seedlab.varieties.iter().any(|v| v.showpieces > 0);
            let (value, priority) = match next {
                Some(left) => (crate::seedlab_window::wait_label(left), 4),
                None if show_ready => ("Schau bereit".to_string(), 2),
                None => ("frei".to_string(), 3),
            };
            chips.push(hud::Chip { label: "Saatstube".into(), value, warn: false, priority });
        }
        chips.push(hud::Chip { label: "Uhr".into(), value: scene::light::current().clock_label(), warn: false, priority: 7 });
        if let Some(status) = self.people.talk().ai_status() {
            let warn = status != farm_folk::ollama::AiStatus::Ready;
            chips.push(hud::Chip { label: "Figuren-KI".into(), value: status.label().to_string(), warn, priority: if warn { 1 } else { 6 } });
        }
        if self.time_offset > 0 {
            chips.push(hud::Chip { label: "Zeitraffer".into(), value: format!("+{} min", self.time_offset / 60), warn: false, priority: 1 });
        }
        let mut stock: Vec<(String, u32)> = state.inventory.iter().map(|(k, v)| (names::ware_name(k), *v)).collect();
        stock.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        hud::HudModel { coins: hud::format_money(state.coins), level: state.level(&self.catalog), xp_frac, xp_text, chips, stock }
    }

    /// Lieblingssorte für das Denkmal (ab Level 100): meiste Schleifen (Gold zählt am meisten), dann meiste Ernten.
    pub(crate) fn monument_variety(&self) -> Option<(String, farm_core::Genome)> {
        let state = self.backend.state();
        if state.level(&self.catalog) < 100 {
            return None;
        }
        let v = state.seedlab.varieties.iter().max_by_key(|v| (v.medals[2] * 100 + v.medals[1] * 10 + v.medals[0], v.harvested, std::cmp::Reverse(v.id)))?;
        Some((v.base.clone(), v.genome))
    }

    /// Name einer Auftragszeile: Ware oder Prachtexemplar einer eigenen Sorte.
    pub(crate) fn ware_label(&self, id: &str) -> String {
        match farm_core::variety_line(id) {
            Some(v) => self.backend.state().seedlab.variety(v).map_or_else(|| "Sorte (verworfen)".into(), |v| format!("Pracht: {}", varieties::short_name(v))),
            None => names::ware_name(id),
        }
    }

    /// Lage der Auftragskarte (oben links im Spielfeld), solange ein Auftrag offen ist.
    pub(crate) fn freight_layout(&self) -> Option<freight_ui::Layout> {
        let order = self.backend.state().freight.order.as_ref()?;
        Some(freight_ui::layout((S16, HUD_H + BAR_H + S16), order.lines.len()))
    }

    /// Kennungen der Waren des offenen Auftrags (für die Kisten auf dem Wagen).
    pub(crate) fn freight_goods(&self) -> Vec<String> {
        let state = self.backend.state();
        let mut goods: Vec<String> = state.freight.order.as_ref().map(|o| o.lines.iter().map(|(id, _)| id.clone()).collect()).unwrap_or_default();
        // Ab Level 50 bringt der Zug die Saatgut-Kiste mit, bis zum ersten Kreuzen (kleine Einführung der Saatstube)
        if state.level(&self.catalog) >= farm_core::SEEDLAB_LEVEL && !state.seedlab.gift_used {
            goods.push("saatgut".into());
        }
        goods
    }

    pub(crate) fn draw_freight(&self, font: Option<&Font>, bold: Option<&Font>) {
        let (Some(order), Some(layout)) = (self.backend.state().freight.order.as_ref(), self.freight_layout()) else { return };
        let state = self.backend.state();
        let rows = order
            .lines
            .iter()
            .map(|(id, need)| freight_ui::Row { name: self.ware_label(id), have: farm_core::freight_have(state, id), need: *need })
            .collect();
        let model = freight_ui::CardModel { rows, reward: money(order.reward_centi), xp: money(order.xp_centi) };
        freight_ui::draw(&model, &layout, pointer(), hud::Fonts { body: font, bold });
    }

    pub(crate) fn draw_hud(&self, font: Option<&Font>, bold: Option<&Font>) {
        let fonts = hud::Fonts { body: font, bold };
        hud::draw_top(&self.hud_model(), fonts, pointer());
        hud::draw_footer(fonts, screen_width() - self.radio_w, self.tool.map(Tool::key), pointer());
        if let Some((msg, at)) = &self.message {
            if get_time() - at < MESSAGE_SECS {
                hud::draw_toast(msg, self.panel_x() / 2.0, fonts);
            }
        }
        if let Some((msg, at)) = &self.banner {
            if get_time() - at < BANNER_SECS {
                let size = 80.0;
                let dim = measure_text(msg, font, size as u16, 1.0);
                text(msg, (self.panel_x() - dim.width) / 2.0, screen_height() / 2.0, size, GOLD, font);
            }
        }
    }
}
