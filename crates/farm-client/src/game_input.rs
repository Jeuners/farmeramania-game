//! Eingabe im Spiel: Tasten, Mausklicks, Gartenleiste, Seitenleiste, Ernten und Verkaufen.

use super::*;

impl Game {
    /// Tasten gelten nur, wenn gerade nicht getippt wird und kein Gespräch offen ist (siehe `input_gate`).
    fn key_pressed(&self, key: KeyCode) -> bool {
        self.keys_enabled && is_key_pressed(key)
    }

    fn key_down(&self, key: KeyCode) -> bool {
        self.keys_enabled && is_key_down(key)
    }

    pub(crate) fn handle_input(&mut self) {
        let (mx, my) = pointer();
        if self.modal_input(mx, my) {
            return;
        }
        let in_panel = mx >= self.panel_x() && my > HUD_H && my < screen_height() - FOOTER_H;

        let pan = 12.0;
        if self.key_down(KeyCode::Left) || self.key_down(KeyCode::A) { self.cam.pan_by((pan, 0.0)); }
        if self.key_down(KeyCode::Right) || self.key_down(KeyCode::D) { self.cam.pan_by((-pan, 0.0)); }
        if self.key_down(KeyCode::Up) || self.key_down(KeyCode::W) { self.cam.pan_by((0.0, pan)); }
        if self.key_down(KeyCode::Down) { self.cam.pan_by((0.0, -pan)); }

        let wheel = mouse_wheel().1;
        if wheel != 0.0 && !self.card_rect.is_some_and(|(x, y, w, h)| mx >= x && mx <= x + w && my >= y && my <= y + h) && !self.over_village(mx, my) {
            if in_panel {
                let next = self.shop_scroll - wheel.signum() * shop_grid::CARD_H;
                let content = self.shop_grid().1.content_h;
                self.shop_scroll = shop_grid::clamp_scroll(next, content, self.shop_view_h());
            } else {
                let factor = if wheel > 0.0 { 1.1 } else { 1.0 / 1.1 };
                self.cam.zoom_at((mx, my), factor); // zoomt auf den Mauszeiger zu
            }
        }
        if self.key_pressed(KeyCode::R) {
            self.fitted_layout = None; // Ansicht neu einpassen
            self.target_angle = 0.0;
        }
        if self.key_pressed(KeyCode::Q) {
            self.target_angle += ROTATE_STEP;
        }
        if self.key_pressed(KeyCode::E) {
            self.target_angle -= ROTATE_STEP;
        }
        // Frei drehen: mittlere Maustaste oder Leertaste + Ziehen
        let drag_rotate = is_mouse_button_down(MouseButton::Middle) || (self.key_down(KeyCode::Space) && is_mouse_button_down(MouseButton::Left));
        if drag_rotate {
            self.iso.angle = iso::wrap_angle(self.iso.angle + (mx - self.last_mouse_x) * DRAG_ROTATE);
            self.target_angle = self.iso.angle;
        }
        self.last_mouse_x = mx;
        if self.key_pressed(KeyCode::T) {
            let back = self.key_down(KeyCode::LeftShift) || self.key_down(KeyCode::RightShift);
            self.warp_time(back);
        }
        if self.key_pressed(KeyCode::S) {
            self.sell_everything();
        }
        if self.key_pressed(KeyCode::H) {
            self.harvest_all();
        }
        if self.key_pressed(KeyCode::V) {
            self.sow_all_fields();
        }
        let over_garden = mx < self.panel_x() && my > HUD_H + BAR_H && my < screen_height() - FOOTER_H;
        if over_garden && self.key_pressed(KeyCode::X) {
            self.remove_at(mx, my);
        }
        self.update_pan(mx, my, over_garden);
        if over_garden {
            let (cx, cy) = self.iso.from_screen(mx, my);
            if (0..=255).contains(&cx) && (0..=255).contains(&cy) {
                let at = (cx as u8, cy as u8);
                let action = if self.key_pressed(KeyCode::U) {
                    Some(Command::Upgrade { x: at.0, y: at.1 })
                } else if self.key_pressed(KeyCode::C) {
                    Some(Command::Clean { x: at.0, y: at.1 })
                } else if self.key_pressed(KeyCode::F) {
                    Some(Command::Fertilize { x: at.0, y: at.1 })
                } else if self.key_pressed(KeyCode::G) {
                    Some(Command::Water { x: at.0, y: at.1 })
                } else {
                    None
                };
                if let Some(command) = action {
                    if let Err(e) = self.submit(command) {
                        self.say(e.to_string());
                    }
                }
            }
        }
        self.update_freight();
        let on_card = self.card_rect.is_some_and(|(x, y, w, h)| mx >= x && mx <= x + w && my >= y && my <= y + h) || self.over_village(mx, my);
        if is_mouse_button_pressed(MouseButton::Left) && !self.key_down(KeyCode::Space) {
            if on_card || self.click_tip(mx, my) {
                return; // Klick gehört der Gesprächskarte oder dem Tipp
            }
            if let (true, Some(tool)) = (over_garden, self.tool) {
                let (x, y) = self.iso.from_screen(mx, my);
                if (0..=255).contains(&x) && (0..=255).contains(&y) {
                    self.apply_tool(tool, x as u8, y as u8);
                }
                return;
            }
            if over_garden {
                if let Some(id) = people_ui::agent_hit(self.people.folk(), &self.iso, (mx, my)) {
                    if self.people.greet_collector(id, unix_secs() as u32) {
                        self.close_talk();
                    } else {
                        self.open_talk(id);
                    }
                    return;
                }
            }
            if self.click_freight(mx, my) {
                return;
            }
            if in_panel {
                self.click_shop(mx, my);
            } else if my > HUD_H && my <= HUD_H + BAR_H && mx < self.panel_x() {
                self.click_garden_bar(mx);
            } else if my > HUD_H + BAR_H && my < screen_height() - FOOTER_H {
                let (x, y) = self.iso.from_screen(mx, my);
                if (0..=u8::MAX as i32).contains(&x) && (0..=u8::MAX as i32).contains(&y) {
                    self.click_cell(x as u8, y as u8);
                }
            }
        }
    }

    /// Zeitraffer um zehn Minuten vor (`T`) oder zurück (`Shift+T`, nie unter die echte Zeit); nur offline.
    pub(crate) fn warp_time(&mut self, back: bool) {
        if self.backend.is_remote() {
            self.say("Zeitraffer gibt es nur offline: der Server bestimmt die Zeit".into());
        } else if back {
            self.time_offset = self.time_offset.saturating_sub(TIME_WARP_SECS);
            self.say(format!("Zeit zurück: Raffer jetzt +{} Minuten", self.time_offset / 60));
        } else {
            self.time_offset += TIME_WARP_SECS;
            self.say(format!("Zeitraffer: +{} Minuten", self.time_offset / 60));
        }
    }

    /// Tasten und Klicks der großen Fenster; `true`, wenn ein Fenster offen ist (dann gilt sonst nichts).
    fn modal_input(&mut self, mx: f32, my: f32) -> bool {
        if self.modal == Some(modal::Modal::Seedlab) && self.seedlab_typing() {
            if is_mouse_button_pressed(MouseButton::Left) {
                self.click_modal(mx, my);
            }
            return true; // beim Umbenennen gehört die Tastatur dem Namen
        }
        let keys = [
            (KeyCode::B, modal::Modal::Breed),
            (KeyCode::M, modal::Modal::Mill),
            (KeyCode::O, modal::Modal::Orders),
            (KeyCode::I, modal::Modal::Stats),
            (KeyCode::K, modal::Modal::Seedlab),
        ];
        for (key, which) in keys {
            if self.key_pressed(key) {
                self.open_modal(which);
            }
        }
        if self.key_pressed(KeyCode::J) {
            self.toggle_helper();
        }
        // Dorfplatz: L öffnet und schließt, Enter öffnet (das Eingabefeld bekommt den Fokus)
        if self.social.is_some() && (self.key_pressed(KeyCode::L) || (!self.village.open && (self.key_pressed(KeyCode::Enter) || self.key_pressed(KeyCode::KpEnter)))) {
            self.village_toggle = true;
        }
        if self.modal.is_some() {
            if self.modal == Some(modal::Modal::Mill) {
                self.mill_wheel((mx, my));
            }
            if self.modal == Some(modal::Modal::Seedlab) {
                self.seedlab_wheel((mx, my));
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                self.click_modal(mx, my);
            }
            return true;
        }
        false
    }

    /// Rechte Maustaste: halten und ziehen verschiebt die Karte; ein Klick ohne Bewegung entfernt das Objekt.
    fn update_pan(&mut self, mx: f32, my: f32, over_garden: bool) {
        if is_mouse_button_pressed(MouseButton::Right) && over_garden {
            self.pan_drag = Some(pan::PanDrag::begin((mx, my)));
        }
        let Some(drag) = self.pan_drag.as_mut() else { return };
        if is_mouse_button_down(MouseButton::Right) {
            let (dx, dy) = drag.update((mx, my));
            self.cam.drag_by((dx, dy)); // die Platte klebt am Zeiger
        } else if let Some(drag) = self.pan_drag.take() {
            if let pan::Release::Click((x, y)) = drag.finish() {
                self.remove_at(x, y);
            }
        }
    }

    /// Neuer Halt des Zugs ohne offenen Auftrag: der Zug bringt einen.
    fn update_freight(&mut self) {
        let layout = self.backend.state().garden.layout;
        let at_station = self.scenery.train_info(layout).is_some_and(|t| t.at_station());
        if at_station && !self.train_at_station {
            self.people.on_train_arrived();
        }
        if at_station && !self.train_at_station && self.backend.state().freight.order.is_none() {
            let _ = self.submit(Command::FreightRequest);
        }
        self.train_at_station = at_station;
    }

    /// Klick auf die Auftragskarte; `true`, wenn sie ihn verbraucht hat.
    fn click_freight(&mut self, mx: f32, my: f32) -> bool {
        let Some(layout) = self.freight_layout() else { return false };
        let command = match freight_ui::hit(&layout, (mx, my)) {
            Some(freight_ui::Hit::Deliver) => Command::FreightDeliver,
            Some(freight_ui::Hit::Decline) => Command::FreightDecline,
            Some(freight_ui::Hit::Card) => return true,
            None => return false,
        };
        if let Err(e) = self.submit(command) {
            self.say(e.to_string());
        }
        true
    }

    pub(crate) fn remove_at(&mut self, mx: f32, my: f32) {
        let (x, y) = self.iso.from_screen(mx, my);
        if !(0..=u8::MAX as i32).contains(&x) || !(0..=u8::MAX as i32).contains(&y) {
            return;
        }
        if let Err(e) = self.submit(Command::Remove { x: x as u8, y: y as u8 }) {
            self.say(e.to_string());
        }
    }

    /// Erst ernten; ist dort nichts, wird gepflanzt. Die Regeln entscheidet allein der Kern.
    pub(crate) fn click_cell(&mut self, x: u8, y: u8) {
        let state = self.backend.state();
        let zone = self.catalog.garden_layouts()[state.garden.layout].zone(x as usize, y as usize);
        if zone > state.garden.zones {
            let owned = state.garden.zones;
            let result = if zone == owned + 1 {
                self.submit(Command::UnlockZone)
            } else {
                self.say(format!("Zone {zone} ist gesperrt: erst Zone {} kaufen", owned + 1));
                Ok(())
            };
            if let Err(e) = result {
                let price = money(zone_price_centi(owned + 1));
                self.say(format!("{e} (Zone {} kostet {price})", owned + 1));
            }
            return;
        }
        let result = match self.submit(Command::Harvest { x, y }) {
            Err(ActionError::NeedsFeeding) => match self.submit(Command::Feed { x, y }) {
                Err(ActionError::NoFeed) => {
                    self.say("Kein Futter im Lager: im Reiter Mühle herstellen".into());
                    Ok(())
                }
                other => other,
            },
            Err(ActionError::NothingThere | ActionError::NotHarvestable) => match self.selected.clone() {
                Some(key) if varieties::selected_variety(Some(&key)).is_some() => {
                    let variety = varieties::selected_variety(Some(&key)).unwrap_or_default();
                    self.submit(Command::PlantVariety { variety, x, y })
                }
                Some(item) => self.submit(Command::Plant { item, x, y }),
                None => {
                    self.say("Erst rechts etwas auswählen".into());
                    Ok(())
                }
            },
            other => other,
        };
        if let Err(e) = result {
            self.say(e.to_string());
        }
    }

    pub(crate) fn ready_plots(&self) -> Vec<(u8, u8)> {
        let now = self.now();
        self.backend
            .state()
            .garden
            .plots
            .iter()
            .filter(|p| {
                self.catalog
                    .item(&p.item)
                    .is_some_and(|i| i.is_harvestable() && PlotStatus::of(p, i, now) == PlotStatus::Ready)
            })
            .map(|p| (p.x, p.y))
            .collect()
    }

    pub(crate) fn harvest_all(&mut self) {
        let ready = self.ready_plots();
        if ready.is_empty() {
            self.say("Nichts erntereif".into());
        }
        let (mut count, mut last_error) = (0, None);
        for (x, y) in ready {
            match self.backend.submit(self.now(), Command::Harvest { x, y }) {
                Ok(events) => {
                    count += 1;
                    if events.iter().any(|e| matches!(e, Event::LevelUp { .. })) {
                        self.banner = Some(("LEVEL UP!".into(), get_time()));
                    }
                }
                Err(e) => last_error = Some(e),
            }
        }
        if count > 0 {
            self.say(format!("{count} Felder/Bäume geerntet"));
        }
        if let Some(e) = last_error {
            self.say(e.to_string());
        }
        if let Some(e) = self.backend.take_persist_error() {
            self.say(format!("SPEICHERN FEHLGESCHLAGEN: {e}"));
        }
    }

    /// Alle leeren Äcker des Gartens mit der gewählten Saat besäen (`V`).
    pub(crate) fn sow_all_fields(&mut self) {
        let variety = varieties::selected_variety(self.selected.as_deref());
        let seed = self.selected.clone().filter(|id| variety.is_some() || self.catalog.item(id).is_some_and(farm_core::Item::is_sown));
        let Some(seed) = seed else {
            self.say("Erst rechts eine Saat auswählen, dann V".into());
            return;
        };
        let empty: Vec<(u8, u8)> = self.backend.state().garden.plots.iter().filter(|p| p.item == farm_core::FIELD_ID).map(|p| (p.x, p.y)).collect();
        if empty.is_empty() {
            self.say("Kein leerer Acker".into());
            return;
        }
        let (mut count, mut last_error) = (0, None);
        for (x, y) in empty {
            let command = match variety {
                Some(variety) => Command::PlantVariety { variety, x, y },
                None => Command::Plant { item: seed.clone(), x, y },
            };
            match self.submit(command) {
                Ok(()) => count += 1,
                Err(e) => last_error = Some(e),
            }
        }
        if count > 0 {
            self.say(format!("{count} Äcker mit {} besät", self.selected_label()));
        }
        if let Some(e) = last_error {
            self.say(e.to_string());
        }
    }

    pub(crate) fn sell_everything(&mut self) {
        let stock: Vec<(String, u32)> = self.backend.state().inventory.iter().map(|(k, v)| (k.clone(), *v)).collect();
        if stock.is_empty() {
            self.say("Lager ist leer".into());
        }
        for (item, quantity) in stock {
            if let Err(e) = self.submit(Command::Sell { item: item.clone(), quantity }) {
                self.say(format!("{item}: {e}"));
            }
        }
    }
}
