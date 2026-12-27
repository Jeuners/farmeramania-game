//! Gartenleiste unter der Kopfzeile: Gärten wechseln/kaufen links, Fenster, Helfer und Drehen rechts.
//! Die Anordnung kommt aus `bar_layout`; Zeichnen und Klick nutzen dieselbe Liste.

use super::*;
use crate::bar_layout::{self, button_w, keyed_w};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BarAction {
    Garden(Command),
    /// Fenster öffnen; None = Helfer an/aus
    Window(Option<modal::Modal>),
    Rotate(f32),
    /// Dorfplatz öffnen/schließen (nur online)
    Village,
}

pub(crate) struct BarButton {
    pub x: f32,
    pub w: f32,
    pub label: String,
    /// Tastenkürzel, klein hinter der Beschriftung
    pub key: Option<&'static str>,
    pub action: BarAction,
}

/// Platz eines Gartens in der Kaufreihenfolge; der Startgarten steht nicht in `GARDEN_ORDER` und kommt zuerst.
fn garden_rank(layout: usize) -> usize {
    GARDEN_ORDER.iter().position(|&l| l == layout).map_or(0, |i| i + 1)
}

impl Game {
    /// Gartenknöpfe: (lange Beschriftung, kurze Beschriftung, Aktion).
    fn garden_entries(&self) -> Vec<(String, String, Command)> {
        let state = self.backend.state();
        // Gezählt wird in der Reihenfolge, in der man Gärten bekommt (der erste ist „Garten 1“), nicht nach der internen Form
        let mut owned = state.owned_layouts();
        owned.sort_by_key(|&layout| garden_rank(layout));
        let mut entries: Vec<(String, String, Command)> =
            owned.iter().enumerate().map(|(i, &layout)| (format!("Garten {}", i + 1), (i + 1).to_string(), Command::SwitchGarden { layout })).collect();
        if let (Some(price), Some(next)) = (garden_price_centi(owned.len()), GARDEN_ORDER.iter().find(|l| !owned.contains(l))) {
            let full = format!("+ Garten {} ({})", owned.len() + 1, money(price));
            entries.push((full, "+".into(), Command::BuyGarden { layout: *next }));
        }
        entries
    }

    /// Rechte Gruppe: (Beschriftung, Taste, Aktion).
    fn tool_entries(&self) -> Vec<(String, Option<&'static str>, BarAction)> {
        let order_open = self.backend.state().freight.order.is_some();
        let seedlab = self.backend.state().level(&self.catalog) >= farm_core::SEEDLAB_LEVEL;
        let helper = if self.helper.on { "Helfer AN" } else { "Helfer" };
        let mut entries = vec![
            ("Zucht".into(), Some("B"), BarAction::Window(Some(modal::Modal::Breed))),
            ("Mühle".into(), Some("M"), BarAction::Window(Some(modal::Modal::Mill))),
            (if order_open { "Aufträge •" } else { "Aufträge" }.into(), Some("O"), BarAction::Window(Some(modal::Modal::Orders))),
            ("Statistik".into(), Some("I"), BarAction::Window(Some(modal::Modal::Stats))),
            ("Saatstube".into(), Some("K"), BarAction::Window(Some(modal::Modal::Seedlab))),
            (helper.into(), Some("J"), BarAction::Window(None)),
            ("< Q".into(), None, BarAction::Rotate(ROTATE_STEP)),
            ("E >".into(), None, BarAction::Rotate(-ROTATE_STEP)),
        ];
        if !seedlab {
            entries.retain(|(_, _, a)| *a != BarAction::Window(Some(modal::Modal::Seedlab))); // erst ab Level 50
        }
        if self.social.is_some() {
            let (unread, online) = self.village_badge;
            let label = if unread > 0 { format!("Dorfplatz •{unread}") } else { format!("Dorfplatz · {online}") };
            entries.insert(0, (label, Some("L"), BarAction::Village));
        }
        entries
    }

    /// Alle sichtbaren Knöpfe der Gartenleiste mit Lage.
    pub(crate) fn bar_buttons(&self) -> Vec<BarButton> {
        let gardens = self.garden_entries();
        let tools = self.tool_entries();
        let full: Vec<f32> = gardens.iter().map(|(l, _, _)| button_w(l)).collect();
        let short: Vec<f32> = gardens.iter().map(|(_, s, _)| button_w(s)).collect();
        let right: Vec<f32> = tools.iter().map(|(l, k, _)| k.map_or_else(|| button_w(l), |k| keyed_w(l, k))).collect();
        let right_short: Vec<f32> = tools.iter().map(|(l, _, _)| button_w(l)).collect();
        let placed = bar_layout::layout(&full, &short, &right, &right_short, self.panel_x());
        let left = placed.left.iter().zip(gardens).map(|(&(x, w), (long, short, command))| BarButton {
            x,
            w,
            label: if placed.compact { short } else { long },
            key: None,
            action: BarAction::Garden(command),
        });
        let right = placed.right.iter().zip(tools).map(|(&(x, w), (label, key, action))| BarButton { x, w, label, key: key.filter(|_| !placed.compact_right), action });
        left.chain(right).collect()
    }

    pub(crate) fn draw_garden_bar(&self, fonts: hud::Fonts) {
        let w = self.panel_x();
        ui::vgradient(0.0, HUD_H, w, BAR_H, ui::color::BG, (0.055, 0.048, 0.038));
        draw_rectangle(0.0, HUD_H + BAR_H - 1.0, w, 1.0, ui::rgba(ui::color::BORDER, 0.45));
        let active = self.backend.state().garden.layout;
        let (mx, my) = pointer();
        for b in self.bar_buttons() {
            let state = match &b.action {
                BarAction::Garden(Command::SwitchGarden { layout }) if *layout == active => hud::BarState::Active,
                BarAction::Garden(Command::BuyGarden { .. }) => hud::BarState::Buy,
                BarAction::Window(Some(m)) if self.modal == Some(*m) => hud::BarState::Active,
                BarAction::Window(None) if self.helper.on => hud::BarState::Active,
                BarAction::Village if self.village.open => hud::BarState::Active,
                BarAction::Village if self.village_badge.0 > 0 => hud::BarState::Buy,
                _ => hud::BarState::Normal,
            };
            let hot = (b.x..=b.x + b.w).contains(&mx) && (HUD_H..=HUD_H + BAR_H).contains(&my);
            let rect = (b.x, HUD_H + 4.0, b.w, BAR_H - 8.0);
            hud::draw_bar_button_keyed(rect, &b.label, b.key, state, hot, fonts);
        }
    }

    pub(crate) fn click_garden_bar(&mut self, mx: f32) {
        let Some(button) = self.bar_buttons().into_iter().find(|b| mx >= b.x && mx <= b.x + b.w) else { return };
        match button.action {
            BarAction::Window(Some(m)) => self.open_modal(m),
            BarAction::Window(None) => self.toggle_helper(),
            BarAction::Rotate(delta) => self.target_angle += delta,
            BarAction::Village => self.village_toggle = true,
            BarAction::Garden(Command::SwitchGarden { layout }) if layout == self.backend.state().garden.layout => {}
            BarAction::Garden(command) => {
                if let Err(e) = self.submit(command) {
                    self.say(e.to_string());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gardens_are_numbered_in_the_order_you_get_them() {
        assert_eq!(garden_rank(GameState::new_game().garden.layout), 0);
        let ranks: Vec<usize> = GARDEN_ORDER.iter().map(|&l| garden_rank(l)).collect();
        assert_eq!(ranks, (1..=GARDEN_ORDER.len()).collect::<Vec<_>>());
    }
}
