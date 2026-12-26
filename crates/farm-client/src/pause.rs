//! Pause-Menü (Esc): dunkle Abdeckung, Karte mit drei Knöpfen. Das Spiel läuft im Hintergrund weiter
//! (Wachstum ist zeitbasiert), nur die Eingabe ruht.

use macroquad::prelude::*;

use crate::ui::{self, color, rgba, Kind, Ui, S16, S24, S32};

const CARD_W: f32 = 360.0;
const BUTTON_W: f32 = CARD_W - 2.0 * S32;
const BUTTON_GAP: f32 = S16;
const _: () = assert!(BUTTON_W > 200.0, "Knöpfe brauchen Breite");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    None,
    Resume,
    MainMenu,
    Quit,
}

/// Höhe der Karte für `buttons` Knöpfe.
pub fn card_height(buttons: usize) -> f32 {
    let n = buttons as f32;
    S24 + 48.0 + S24 + n * ui::TARGET_H + (n - 1.0).max(0.0) * BUTTON_GAP + S32
}

pub fn frame(ui: &mut Ui, resume_hint: &str) -> PauseAction {
    let (w, h) = (screen_width(), screen_height());
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.04, 0.03, 0.02, 0.62));
    let card_h = card_height(3);
    let (x, y) = ((w - CARD_W) / 2.0, (h - card_h) / 2.0);
    ui::rounded(x, y, CARD_W, card_h, ui::CARD_RADIUS, rgba(color::SURFACE, 1.0));
    let title = "Pause";
    let size = 36.0;
    let tw = ui::tracked_width(title, size, ui.fonts.display.as_ref(), -0.5);
    ui::tracked(title, x + (CARD_W - tw) / 2.0, y + S24 + 34.0, size, rgba(color::TEXT, 1.0), ui.fonts.display.as_ref(), -0.5);
    let hint_w = measure_text(resume_hint, ui.fonts.body.as_ref(), 14, 1.0).width;
    draw_text_ex(resume_hint, x + (CARD_W - hint_w) / 2.0, y + S24 + 58.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 14, color: rgba(color::MUTED, 1.0), ..Default::default() });
    let top = y + S24 + 48.0 + S24;
    let bx = x + S32;
    let step = ui::TARGET_H + BUTTON_GAP;
    if ui.button("pause_resume", "Weiterspielen", bx, top, BUTTON_W, Kind::Primary) {
        return PauseAction::Resume;
    }
    if ui.button("pause_menu", "Hauptmenü", bx, top + step, BUTTON_W, Kind::Secondary) {
        return PauseAction::MainMenu;
    }
    if ui.button("pause_quit", "Beenden", bx, top + 2.0 * step, BUTTON_W, Kind::Quiet) {
        return PauseAction::Quit;
    }
    PauseAction::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_grows_with_its_buttons_and_fits_a_small_window() {
        assert!(card_height(3) > card_height(2));
        assert!(card_height(3) < 480.0, "muss in ein kleines Fenster passen");
    }
}
