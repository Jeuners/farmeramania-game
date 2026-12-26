//! Karte für den Frachtauftrag des Zugs: Waren mit Vorrat, Belohnung, „Liefern“ und „Ablehnen“.

use macroquad::prelude::*;

use crate::hud::{self, BarState, Fonts};
use crate::ui::{self, color, rgba, S16, S8};

pub const CARD_W: f32 = 300.0;
const TITLE_H: f32 = 36.0;
const ROW_H: f32 = 28.0;
const REWARD_H: f32 = 30.0;
const BUTTON_H: f32 = 40.0;

pub type Rect = (f32, f32, f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Deliver,
    Decline,
    Card,
}

pub struct Layout {
    pub card: Rect,
    pub deliver: Rect,
    pub decline: Rect,
}

pub struct Row {
    pub name: String,
    pub have: u32,
    pub need: u32,
}

pub struct CardModel {
    pub rows: Vec<Row>,
    pub reward: String,
    pub xp: String,
}

impl CardModel {
    pub fn complete(&self) -> bool {
        self.rows.iter().all(|r| r.have >= r.need)
    }
}

pub fn layout(origin: (f32, f32), rows: usize) -> Layout {
    let (x, y) = origin;
    let h = S16 + TITLE_H + rows as f32 * ROW_H + REWARD_H + S8 + BUTTON_H + S16;
    let buttons_y = y + h - S16 - BUTTON_H;
    let button_w = (CARD_W - 2.0 * S16 - S8) / 2.0;
    Layout {
        card: (x, y, CARD_W, h),
        deliver: (x + S16, buttons_y, button_w, BUTTON_H),
        decline: (x + S16 + button_w + S8, buttons_y, button_w, BUTTON_H),
    }
}

fn inside(r: Rect, p: (f32, f32)) -> bool {
    p.0 >= r.0 && p.0 <= r.0 + r.2 && p.1 >= r.1 && p.1 <= r.1 + r.3
}

pub fn hit(layout: &Layout, p: (f32, f32)) -> Option<Hit> {
    if inside(layout.deliver, p) {
        Some(Hit::Deliver)
    } else if inside(layout.decline, p) {
        Some(Hit::Decline)
    } else if inside(layout.card, p) {
        Some(Hit::Card)
    } else {
        None
    }
}

fn text(s: &str, x: f32, y: f32, size: f32, c: Color, font: Option<&Font>) {
    draw_text_ex(s, x, y, TextParams { font, font_size: size as u16, color: c, ..Default::default() });
}

pub fn draw(model: &CardModel, l: &Layout, mouse: (f32, f32), fonts: Fonts) {
    let (x, y, w, h) = l.card;
    ui::rounded(x - 2.0, y - 2.0, w + 4.0, h + 4.0, ui::CARD_RADIUS + 2.0, rgba(color::BORDER, 0.8));
    ui::rounded(x, y, w, h, ui::CARD_RADIUS, rgba(color::BG, 0.97));
    text("FRACHT AM BAHNHOF", x + S16, y + S16 + 14.0, 13.0, rgba(color::ACCENT, 1.0), fonts.bold);
    for (i, row) in model.rows.iter().enumerate() {
        let ry = y + S16 + TITLE_H + i as f32 * ROW_H + 18.0;
        let enough = row.have >= row.need;
        text(&row.name, x + S16, ry, 17.0, rgba(color::TEXT, 1.0), fonts.body);
        let count = format!("{} / {}", row.have.min(row.need), row.need);
        let cw = measure_text(&count, fonts.bold, 16, 1.0).width;
        let c = if enough { color::BRAND_HOVER } else { color::DANGER };
        let c = if enough { ui::mix(c, color::ON_BRAND, 0.55) } else { c };
        text(&count, x + w - S16 - cw, ry, 16.0, rgba(c, 1.0), fonts.bold);
    }
    let ry = y + S16 + TITLE_H + model.rows.len() as f32 * ROW_H + 20.0;
    text(&format!("+{} Münzen · +{} XP", model.reward, model.xp), x + S16, ry, 15.0, rgba(color::MUTED, 1.0), fonts.body);
    let ready = model.complete();
    hud::draw_bar_button(l.deliver, "Liefern", if ready { BarState::Active } else { BarState::Normal }, ready && inside(l.deliver, mouse), fonts);
    hud::draw_bar_button(l.decline, "Ablehnen", BarState::Normal, inside(l.decline, mouse), fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_grows_with_the_rows_and_keeps_buttons_inside() {
        let (a, b) = (layout((10.0, 10.0), 1), layout((10.0, 10.0), 3));
        assert!(b.card.3 > a.card.3);
        for l in [&a, &b] {
            for r in [l.deliver, l.decline] {
                assert!(r.0 >= l.card.0 && r.0 + r.2 <= l.card.0 + l.card.2, "Knopf seitlich innerhalb");
                assert!(r.1 + r.3 <= l.card.1 + l.card.3, "Knopf unten innerhalb");
                assert!(r.3 >= 36.0 && r.2 >= 100.0, "klickbar groß genug");
            }
            assert!(l.deliver.0 + l.deliver.2 < l.decline.0, "Knöpfe überlappen nicht");
        }
    }

    #[test]
    fn clicks_find_the_right_target() {
        let l = layout((10.0, 10.0), 2);
        let centre = |r: Rect| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        assert_eq!(hit(&l, centre(l.deliver)), Some(Hit::Deliver));
        assert_eq!(hit(&l, centre(l.decline)), Some(Hit::Decline));
        assert_eq!(hit(&l, (l.card.0 + 5.0, l.card.1 + 5.0)), Some(Hit::Card));
        assert_eq!(hit(&l, (0.0, 0.0)), None);
    }

    #[test]
    fn an_order_is_complete_only_with_every_ware() {
        let row = |have, need| Row { name: "x".into(), have, need };
        let mut m = CardModel { rows: vec![row(3, 3), row(1, 2)], reward: String::new(), xp: String::new() };
        assert!(!m.complete());
        m.rows[1].have = 5;
        assert!(m.complete());
    }
}
