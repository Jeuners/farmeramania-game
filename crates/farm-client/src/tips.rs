//! Tipps für die ersten Minuten eines neuen Spiels: ein Satz, was als Nächstes zu tun ist. Der Schritt ergibt sich nur aus
//! dem Spielstand; wer das `×` anklickt, sieht nie wieder einen Tipp (`tipps.json` im Datenordner).

use std::path::PathBuf;

use farm_core::{Catalog, GameState, PlotStatus};
use macroquad::prelude::*;

use crate::hud::{Fonts, FOOTER_H};
use crate::ui::{self, color, rgba, S16, S24, S8};
use crate::Game;

/// Ab diesem Level gilt man als eingespielt (alte Spielstände haben keine vollständige Statistik).
const MAX_LEVEL: u32 = 8;
const STEPS: usize = 4;
const HEIGHT: f32 = 44.0;
/// Über der Meldungszeile, damit beides zugleich lesbar bleibt.
const ABOVE_FOOTER: f32 = 108.0;

/// Welcher Schritt gerade dran ist: (Nummer ab 1, Text); `None`, wenn der Einstieg geschafft ist.
pub fn next(state: &GameState, catalog: &Catalog, now: u64) -> Option<(usize, &'static str)> {
    let stats = &state.stats;
    if stats.freight_done > 0 || state.level(catalog) > MAX_LEVEL {
        return None;
    }
    if stats.planted == 0 {
        return Some((1, "Klick auf die helle Wiese. Die Kresse ist schon ausgewählt."));
    }
    if stats.harvested.is_empty() {
        let ripe = state.garden.plots.iter().any(|p| catalog.item(&p.item).is_some_and(|i| i.is_harvestable() && PlotStatus::of(p, i, now) == PlotStatus::Ready));
        return Some((2, if ripe { "Es ist etwas reif! Klick darauf, um zu ernten." } else { "Gut! Säe ruhig noch mehr. Kresse ist nach einer Minute reif." }));
    }
    if stats.sold.is_empty() {
        return Some((3, "Mit der Taste S verkaufst du, was im Lager liegt."));
    }
    Some((4, if state.freight.order.is_some() { "Der Zug hat bestellt. Taste J: Der Helfer erledigt es für dich." } else { "Gleich hält der Zug am Bahnhof und bringt einen Auftrag." }))
}

/// Merkt sich, ob der Spieler die Tipps weggeklickt hat.
pub struct Tips {
    path: PathBuf,
    off: bool,
    close: Option<(f32, f32, f32, f32)>,
}

impl Tips {
    pub fn new(path: PathBuf) -> Self {
        let off = std::fs::read_to_string(&path).is_ok_and(|t| t.contains("\"aus\":true"));
        Self { path, off, close: None }
    }

    fn dismiss(&mut self) {
        self.off = true;
        self.close = None;
        if let Err(e) = std::fs::write(&self.path, "{\"aus\":true}\n") {
            eprintln!("Tipps: Einstellung nicht gespeichert: {e}");
        }
    }
}

impl Game {
    /// Klick auf das `×`? Dann verschwinden die Tipps, und der Klick gehört niemand anderem.
    pub(crate) fn click_tip(&mut self, mx: f32, my: f32) -> bool {
        let hit = self.tips.close.is_some_and(|(x, y, w, h)| (x..=x + w).contains(&mx) && (y..=y + h).contains(&my));
        if hit {
            self.tips.dismiss();
        }
        hit
    }

    pub(crate) fn draw_tip(&mut self, fonts: Fonts) {
        self.tips.close = None;
        if self.tips.off || self.modal.is_some() || self.talk_open.is_some() {
            return;
        }
        let Some((step, line)) = next(self.backend.state(), &self.catalog, self.now()) else { return };
        let label = format!("Tipp {step}/{STEPS}");
        let label_w = measure_text(&label, fonts.bold, 15, 1.0).width;
        let area = self.panel_x();
        let fixed = S24 + label_w + S16 + S8 + HEIGHT;
        let (line, size) = crate::shop::fit_text(line, area - 2.0 * S16 - fixed, &[18.0, 16.0, 14.0], |t, s| measure_text(t, fonts.body, s as u16, 1.0).width);
        let line_w = measure_text(&line, fonts.body, size as u16, 1.0).width;
        let w = fixed + line_w;
        let (x, y) = ((area - w) / 2.0, screen_height() - FOOTER_H - ABOVE_FOOTER);
        ui::soft_shadow(x, y, w, HEIGHT, HEIGHT / 2.0, 0.5);
        ui::pill(x - 1.5, y - 1.5, w + 3.0, HEIGHT + 3.0, rgba(color::ACCENT, 0.85));
        ui::pill(x, y, w, HEIGHT, rgba(color::SURFACE, 1.0));
        let base = y + HEIGHT / 2.0;
        draw_text_ex(&label, x + S24, base + 5.0, TextParams { font: fonts.bold, font_size: 15, color: rgba(color::ACCENT, 1.0), ..Default::default() });
        draw_text_ex(&line, x + S24 + label_w + S16, base + size * 0.34, TextParams { font: fonts.body, font_size: size as u16, color: rgba(color::TEXT, 1.0), ..Default::default() });
        let (cx, cy) = (x + w - HEIGHT / 2.0, base);
        self.tips.close = Some((x + w - HEIGHT, y, HEIGHT, HEIGHT));
        for s in [-1.0, 1.0] {
            draw_line(cx - 5.0, cy - 5.0 * s, cx + 5.0, cy + 5.0 * s, 2.0, rgba(color::MUTED, 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::{apply, Command};

    fn spot(c: &Catalog, s: &GameState) -> (u8, u8) {
        let layout = &c.garden_layouts()[s.garden.layout];
        (0..22usize).flat_map(|y| (0..22usize).map(move |x| (x, y))).find(|&(x, y)| layout.is_buildable(x, y) && layout.zone(x, y) == 1).map(|(x, y)| (x as u8, y as u8)).unwrap()
    }

    #[test]
    fn a_new_player_is_led_from_sowing_to_the_first_order() {
        let c = Catalog::embedded().unwrap();
        let mut s = GameState::new_game();
        assert_eq!(next(&s, &c, 0).unwrap().0, 1);
        let (x, y) = spot(&c, &s);
        s = apply(&s, &c, 0, &Command::Plant { item: "cress".into(), x, y }).unwrap().0;
        assert!(next(&s, &c, 1).unwrap().1.contains("Minute"));
        assert!(next(&s, &c, 100).unwrap().1.contains("reif"));
        s = apply(&s, &c, 100, &Command::Harvest { x, y }).unwrap().0;
        assert_eq!(next(&s, &c, 100).unwrap().0, 3);
        s.stats.sold.insert("cress".into(), 2);
        assert_eq!(next(&s, &c, 100).unwrap().0, STEPS);
        s.stats.freight_done = 1;
        assert_eq!(next(&s, &c, 100), None);
    }

    #[test]
    fn experienced_players_never_see_tips_even_with_empty_statistics() {
        let c = Catalog::embedded().unwrap();
        let mut s = GameState::new_game();
        s.xp_centi = 10_000_000;
        assert_eq!(next(&s, &c, 0), None);
    }

    #[test]
    fn dismissing_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tipps.json");
        let mut t = Tips::new(path.clone());
        assert!(!t.off);
        t.dismiss();
        assert!(Tips::new(path).off);
    }
}
