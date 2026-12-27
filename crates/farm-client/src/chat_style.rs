//! Aussehen des Chats: Sprechblasen-Layout, Zeichen-für-Zeichen-Einblenden, hüpfende Tipp-Punkte, Porträt der Figur.
//! Die Rechnerei (Layout, Zeitverläufe) ist rein und getestet; gezeichnet wird mit einfachen Formen.

use farm_folk::agent::{Agent, Hat};
use farm_folk::talk::{Line, Source, Who};
use macroquad::prelude::*;

use crate::ui::{self, color, rgba};

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;
pub const GAP: f32 = 8.0;
pub const LINE_H: f32 = 21.0;
pub const FONT: f32 = 16.0;
/// Anteil der Kartenbreite, den eine Blase höchstens einnimmt.
const MAX_FRACTION: f32 = 0.84;
const TYPING_W: f32 = 58.0;
const TYPING_H: f32 = 34.0;

/// Eine Sprechblase relativ zur linken oberen Ecke des Chat-Bereichs.
#[derive(Debug, Clone, PartialEq)]
pub struct Bubble {
    pub who: Who,
    pub source: Source,
    pub rows: Vec<String>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Index der Zeile im Verlauf (für das Einblenden)
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatLayout {
    pub bubbles: Vec<Bubble>,
    /// Platz der Tipp-Anzeige (x, y, w, h), wenn die Figur gerade überlegt
    pub typing: Option<(f32, f32, f32, f32)>,
    pub height: f32,
}

/// Ordnet den Verlauf als Blasen an: Figur links, Spieler rechts; ältere fallen heraus, wenn es nicht in `max_h` passt.
pub fn chat_layout(lines: &[Line], inner_w: f32, measure: &dyn Fn(&str) -> f32, max_h: f32, thinking: bool) -> ChatLayout {
    let max_w = inner_w * MAX_FRACTION;
    let text_w = max_w - 2.0 * PAD_X;
    let mut items: Vec<(usize, &Line, Vec<String>, f32, f32)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let rows = crate::talk_ui::wrap(&line.text, text_w, measure);
        if rows.is_empty() {
            continue;
        }
        let widest = rows.iter().map(|r| measure(r)).fold(0.0, f32::max);
        let w = (widest + 2.0 * PAD_X).min(max_w);
        let h = rows.len() as f32 * LINE_H + 2.0 * PAD_Y;
        items.push((index, line, rows, w, h));
    }
    let typing_h = if thinking { TYPING_H + GAP } else { 0.0 };
    let mut total: f32 = items.iter().map(|i| i.4 + GAP).sum::<f32>() + typing_h - if items.is_empty() { 0.0 } else { GAP * 0.0 };
    while total > max_h && items.len() > 1 {
        let dropped = items.remove(0);
        total -= dropped.4 + GAP;
    }
    let mut y = 0.0;
    let mut bubbles = Vec::new();
    for (index, line, rows, w, h) in items {
        let x = if line.who == Who::Player { inner_w - w } else { 0.0 };
        bubbles.push(Bubble { who: line.who, source: line.source, rows, x, y, w, h, index });
        y += h + GAP;
    }
    let typing = thinking.then_some((0.0, y, TYPING_W, TYPING_H));
    let height = if thinking { y + TYPING_H } else { (y - GAP).max(0.0) };
    ChatLayout { bubbles, typing, height }
}

/// Wie viele Zeichen einer Antwort `age` Sekunden nach ihrem Erscheinen schon zu sehen sind.
pub fn chars_visible(age: f32, chars_per_sec: f32, total: usize) -> usize {
    if age <= 0.0 {
        return 0;
    }
    ((age * chars_per_sec) as usize).min(total)
}

/// Senkrechter Versatz der drei Tipp-Punkte (0 = Ruhe, bis −5 Pixel nach oben), zeitversetzt.
pub fn dot_offsets(time: f32) -> [f32; 3] {
    std::array::from_fn(|i| -(5.0 * (time * 7.0 - i as f32 * 0.9).sin().max(0.0)))
}

/// 0 → 1 mit weichem Auslaufen, für das Hereingleiten der Karte (`age` in Sekunden, `duration` Länge).
pub fn appear(age: f32, duration: f32) -> f32 {
    let t = (age / duration.max(0.001)).clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// Blinzelt die Figur gerade? Etwa alle drei Sekunden für eine Zehntelsekunde, je Figur versetzt.
pub fn blinking(time: f32, seed: u32) -> bool {
    ((time + seed as f32 * 0.7) % 3.1) < 0.12
}

/// Wie viele Zeichen pro Sekunde eingeblendet werden (Modell etwas langsamer als eine Vorlage, damit es „gedacht“ wirkt).
pub fn reveal_speed(source: Source) -> f32 {
    match source {
        Source::Model => 55.0,
        _ => 80.0,
    }
}

/// Zeichnet `rows` und blendet insgesamt nur `visible` Zeichen ein.
pub fn draw_rows(rows: &[String], x: f32, y: f32, mut visible: usize, size: f32, c: Color, font: Option<&Font>) {
    for (i, row) in rows.iter().enumerate() {
        if visible == 0 {
            return;
        }
        let count = row.chars().count();
        let shown: String = row.chars().take(visible.min(count)).collect();
        visible = visible.saturating_sub(count);
        draw_text_ex(&shown, x, y + i as f32 * LINE_H + 15.0, TextParams { font, font_size: size as u16, color: c, ..Default::default() });
    }
}

/// Eine Sprechblase mit Rundung; Antworten vom Modell bekommen eine feine Akzentkante.
pub fn draw_bubble(b: &Bubble, origin: (f32, f32), shown: usize, font: Option<&Font>) {
    let (x, y) = (origin.0 + b.x, origin.1 + b.y);
    let player = b.who == Who::Player;
    let fill = if player { color::BRAND } else { color::SURFACE_HI };
    if b.source == Source::Model {
        ui::rounded(x - 1.0, y - 1.0, b.w + 2.0, b.h + 2.0, 15.0, rgba(color::ACCENT, 0.55));
    }
    ui::rounded(x, y, b.w, b.h, 14.0, rgba(fill, 1.0));
    let text_color = if player { color::ON_BRAND } else { color::TEXT };
    draw_rows(&b.rows, x + PAD_X, y + PAD_Y, shown, FONT, rgba(text_color, 1.0), font);
}

/// Die Tipp-Anzeige: Blase mit drei hüpfenden Punkten.
pub fn draw_typing(rect: (f32, f32, f32, f32), origin: (f32, f32), time: f32) {
    let (x, y, w, h) = (origin.0 + rect.0, origin.1 + rect.1, rect.2, rect.3);
    ui::rounded(x, y, w, h, 14.0, rgba(color::SURFACE_HI, 1.0));
    for (i, dy) in dot_offsets(time).iter().enumerate() {
        let pulse = 0.55 + 0.45 * ((time * 3.0 - i as f32 * 0.6).sin() * 0.5 + 0.5);
        draw_circle(x + 16.0 + i as f32 * 13.0, y + h / 2.0 + dy, 3.6, rgba(ui::mix(color::MUTED, color::TEXT, pulse), 1.0));
    }
}

/// Porträt der Figur: Schultern, Kopf, Haare, Hut, Augen (blinzeln, schauen beim Überlegen nach oben), Mund (spricht).
pub fn draw_portrait(agent: &Agent, rect: (f32, f32, f32, f32), time: f32, thinking: bool, speaking: bool) {
    let (x, y, w, h) = rect;
    let look = &agent.look;
    let rgb = |c: (f32, f32, f32)| Color::new(c.0, c.1, c.2, 1.0);
    let shade = |c: (f32, f32, f32), f: f32| Color::new((c.0 * f).min(1.0), (c.1 * f).min(1.0), (c.2 * f).min(1.0), 1.0);
    ui::rounded(x, y, w, h, 12.0, rgba(color::SURFACE_HI, 1.0));
    let (cx, cy, r) = (x + w / 2.0, y + h * 0.46, w * 0.5);
    // Schultern
    draw_ellipse(cx, y + h - 1.0, r * 0.82, r * 0.5, 0.0, rgb(look.shirt));
    // Haare hinten
    let hair = rgb(look.hair);
    if look.hair_style != 3 {
        draw_circle(cx, cy - r * 0.04, r * 0.5, hair);
        if look.hair_style == 2 {
            draw_ellipse(cx - r * 0.42, cy + r * 0.22, r * 0.16, r * 0.4, 0.0, hair);
            draw_ellipse(cx + r * 0.42, cy + r * 0.22, r * 0.16, r * 0.4, 0.0, hair);
        }
    }
    // Kopf
    draw_circle(cx, cy + r * 0.04, r * 0.42, rgb(look.skin));
    draw_circle(cx - r * 0.12, cy - r * 0.08, r * 0.14, shade(look.skin, 1.12));
    if look.hair_style != 3 {
        draw_circle(cx, cy - r * 0.3, r * 0.34, hair); // Pony
        draw_circle(cx + r * 0.12, cy - r * 0.2, r * 0.2, rgb(look.skin));
    }
    // Hut
    match look.hat {
        Hat::None => {}
        Hat::Straw => {
            let straw = (0.88, 0.76, 0.42);
            draw_ellipse(cx, cy - r * 0.36, r * 0.82, r * 0.2, 0.0, shade(straw, 0.85));
            draw_circle(cx, cy - r * 0.5, r * 0.34, rgb(straw));
            draw_ellipse(cx, cy - r * 0.4, r * 0.34, r * 0.07, 0.0, Color::new(0.55, 0.25, 0.2, 1.0));
        }
        Hat::Cap | Hat::Denim => {
            let cap = shade(look.shirt, 0.8);
            draw_circle(cx, cy - r * 0.34, r * 0.44, cap);
            draw_ellipse(cx + r * 0.26, cy - r * 0.2, r * 0.36, r * 0.1, 0.0, shade(look.shirt, 0.62));
        }
        Hat::Beret => draw_ellipse(cx + r * 0.1, cy - r * 0.42, r * 0.6, r * 0.2, 0.15, Color::new(0.7, 0.18, 0.2, 1.0)),
        Hat::Conductor => {
            draw_rectangle(cx - r * 0.36, cy - r * 0.72, r * 0.72, r * 0.4, Color::new(0.13, 0.2, 0.38, 1.0));
            draw_rectangle(cx - r * 0.38, cy - r * 0.42, r * 0.76, r * 0.1, Color::new(0.9, 0.75, 0.25, 1.0));
        }
        Hat::Kerchief => draw_circle(cx, cy - r * 0.34, r * 0.42, Color::new(0.85, 0.3, 0.35, 1.0)),
    }
    // Augen: schauen beim Überlegen nach oben rechts, blinzeln gelegentlich
    let (ex, ey) = if thinking { (r * 0.05, -r * 0.05) } else { (0.0, 0.0) };
    if blinking(time, agent.id) {
        for s in [-1.0, 1.0] {
            draw_line(cx + s * r * 0.17 - r * 0.07, cy + r * 0.06, cx + s * r * 0.17 + r * 0.07, cy + r * 0.06, 1.6, Color::new(0.1, 0.08, 0.08, 1.0));
        }
    } else {
        for s in [-1.0, 1.0] {
            draw_circle(cx + s * r * 0.17 + ex, cy + r * 0.05 + ey, r * 0.055, Color::new(0.1, 0.08, 0.08, 1.0));
        }
    }
    // Mund: spricht (öffnet und schließt), sonst ein kleines Lächeln
    let mouth_y = cy + r * 0.25;
    if speaking {
        let open = (time * 14.0).sin().abs();
        draw_ellipse(cx, mouth_y, r * 0.09, r * (0.03 + 0.06 * open), 0.0, Color::new(0.35, 0.12, 0.1, 1.0));
    } else {
        draw_line(cx - r * 0.1, mouth_y, cx + r * 0.1, mouth_y + r * 0.02, 1.4, Color::new(0.4, 0.2, 0.18, 1.0));
    }
    // alles unterhalb des Rahmens abdecken (die Schultern ragen sonst heraus)
    draw_rectangle(x - 2.0, y + h, w + 4.0, 22.0, rgba(color::BG, 1.0));
    draw_rectangle_lines(x, y, w, h, 2.0, rgba(color::BORDER, 1.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> f32 {
        s.chars().count() as f32 * 8.0
    }

    fn line(who: Who, text: &str, source: Source) -> Line {
        Line { who, text: text.into(), source, action: None }
    }

    #[test]
    fn the_character_speaks_from_the_left_and_the_player_from_the_right() {
        let l = chat_layout(&[line(Who::Agent, "Hallo!", Source::Template), line(Who::Player, "Hi", Source::Player)], 340.0, &chars, 400.0, false);
        assert_eq!(l.bubbles[0].x, 0.0);
        assert!((l.bubbles[1].x + l.bubbles[1].w - 340.0).abs() < 0.01, "rechtsbündig");
        assert!(l.bubbles[1].y > l.bubbles[0].y, "untereinander");
    }

    #[test]
    fn bubbles_never_exceed_their_maximum_width_and_wrap_long_text() {
        let long = "ein ziemlich langer Satz der auf jeden Fall umbrochen werden muss weil er sonst nicht passt";
        let l = chat_layout(&[line(Who::Agent, long, Source::Model)], 340.0, &chars, 400.0, false);
        let b = &l.bubbles[0];
        assert!(b.w <= 340.0 * MAX_FRACTION + 0.01);
        assert!(b.rows.len() >= 2);
        assert_eq!(b.rows.join(" "), long);
        assert!((b.h - (b.rows.len() as f32 * LINE_H + 2.0 * PAD_Y)).abs() < 0.01);
    }

    #[test]
    fn the_oldest_messages_drop_out_when_the_chat_gets_too_tall_but_the_last_one_stays() {
        let lines: Vec<Line> = (0..30).map(|i| line(if i % 2 == 0 { Who::Player } else { Who::Agent }, &format!("Nachricht Nummer {i}"), Source::Template)).collect();
        let l = chat_layout(&lines, 340.0, &chars, 200.0, true);
        assert!(l.height <= 200.0 + 0.01, "{}", l.height);
        assert_eq!(l.bubbles.last().unwrap().index, 29);
        assert!(l.bubbles[0].index > 20);
        assert_eq!(l.bubbles[0].y, 0.0, "oben angeschlagen");
        assert!(l.typing.is_some());
        let single = chat_layout(&lines[..1], 340.0, &chars, 1.0, false);
        assert_eq!(single.bubbles.len(), 1, "wenigstens die letzte Nachricht bleibt");
    }

    #[test]
    fn the_typing_bubble_comes_after_the_last_message_and_adds_height() {
        let lines = [line(Who::Player, "Hallo", Source::Player)];
        let (without, with) = (chat_layout(&lines, 340.0, &chars, 400.0, false), chat_layout(&lines, 340.0, &chars, 400.0, true));
        let t = with.typing.unwrap();
        assert!(t.1 >= without.bubbles[0].y + without.bubbles[0].h);
        assert!(with.height > without.height);
        assert!(without.typing.is_none());
    }

    #[test]
    fn an_empty_chat_has_no_height() {
        let l = chat_layout(&[], 340.0, &chars, 400.0, false);
        assert!(l.bubbles.is_empty() && l.height == 0.0);
    }

    #[test]
    fn text_appears_character_by_character_and_never_overshoots() {
        assert_eq!(chars_visible(-1.0, 50.0, 10), 0);
        assert_eq!(chars_visible(0.0, 50.0, 10), 0);
        assert_eq!(chars_visible(0.1, 50.0, 10), 5);
        assert_eq!(chars_visible(9.0, 50.0, 10), 10);
        assert_eq!(chars_visible(1.0, 50.0, 0), 0);
        assert!(reveal_speed(Source::Model) < reveal_speed(Source::Template));
    }

    #[test]
    fn rows_are_revealed_across_line_breaks_in_order() {
        // Reine Prüfung der Zählung: 5 Zeichen sichtbar, erste Zeile 3 Zeichen → zweite zeigt 2
        let rows = vec!["abc".to_string(), "defgh".to_string()];
        let mut visible = 5usize;
        let mut shown = Vec::new();
        for row in &rows {
            let n = row.chars().count();
            shown.push(row.chars().take(visible.min(n)).collect::<String>());
            visible = visible.saturating_sub(n);
        }
        assert_eq!(shown, vec!["abc", "de"]);
    }

    #[test]
    fn the_dots_bounce_upwards_in_a_wave_and_stay_bounded() {
        let mut seen_motion = [false; 3];
        for step in 0..200 {
            let o = dot_offsets(step as f32 * 0.02);
            for (i, v) in o.iter().enumerate() {
                assert!((-5.0..=0.0).contains(v), "{v}");
                seen_motion[i] |= *v < -1.0;
            }
        }
        assert!(seen_motion.iter().all(|m| *m), "jeder Punkt hüpft");
        assert_ne!(dot_offsets(0.3)[0], dot_offsets(0.3)[1], "zeitversetzt");
    }

    #[test]
    fn the_card_slides_in_smoothly() {
        assert_eq!(appear(0.0, 0.25), 0.0);
        assert_eq!(appear(1.0, 0.25), 1.0);
        let mid = appear(0.1, 0.25);
        assert!(mid > 0.4 && mid < 1.0);
        assert!(appear(0.05, 0.25) < appear(0.1, 0.25), "steigt monoton");
    }

    #[test]
    fn blinking_is_short_and_regular() {
        let closed = (0..620).filter(|i| blinking(*i as f32 * 0.01, 3)).count();
        assert!((10..=40).contains(&closed), "{closed} von 620 Zeitpunkten geschlossen");
        assert_ne!((0..310).filter(|i| blinking(*i as f32 * 0.01, 1)).count(), 0);
    }
}
