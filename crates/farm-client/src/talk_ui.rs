//! Gesprächskarte: Name, Persona, Vertrauen, Verlauf, Schnellantworten als Pillen und (bei bereiter KI) ein Textfeld.
//! Die KI ist anfangs aus: ein Knopf „Mit KI reden“ startet sie, „KI aus“ im Kopf schaltet sie wieder ab.
//! Aufbau und Treffer sind reine Funktionen (testbar ohne Fenster); gezeichnet wird mit dem Designsystem aus `ui`/`hud`.

use farm_folk::agent::Agent;
use farm_folk::talk::{Line, Say, Who};
use macroquad::prelude::*;

use crate::chat_style;
use crate::hud::{self, BarState};
use crate::ui::{self, color, rgba, Ui, S16, S8};

pub const CARD_W: f32 = 380.0;
const PILL_H: f32 = 34.0;
const PILL_GAP: f32 = 8.0;
const HEADER_H: f32 = 80.0;
const PERSONA_H: f32 = 40.0;
const PERSONA_LINES: usize = 2;
/// Höhe des Chat-Bereichs: mindestens zwei Zeilen, höchstens so viel (ältere Nachrichten fallen heraus).
const MIN_CHAT_H: f32 = 52.0;
const MAX_CHAT_H: f32 = 250.0;
const PORTRAIT: f32 = 54.0;
const SLIDE_SECS: f32 = 0.28;
const SLIDE_DIST: f32 = 30.0;
const INPUT_ID: &str = "talk_input";
const INPUT_CHARS: usize = 160;

pub type Rect = (f32, f32, f32, f32);

/// Kurze Beschriftung einer Bitte nach ihrer Art.
pub fn request_label(tag: farm_folk::brain::Tag) -> &'static str {
    use farm_folk::brain::Tag;
    match tag {
        Tag::Harvest => "Bitte: ernten",
        Tag::Feed => "Bitte: füttern",
        Tag::Tend => "Bitte: pflegen",
        Tag::Meet => "Bitte: zum Zug",
        Tag::Rest => "Bitte: ausruhen",
        _ => "Bitte",
    }
}

/// Die festen Schnellantworten plus die Bitten, die gerade möglich sind.
pub fn pills_for(requests: Vec<(String, farm_folk::brain::Tag, String)>) -> Vec<Pill> {
    let mut pills = vec![
        Pill { label: "Hallo!".into(), say: Say::Greet },
        Pill { label: "Was machst du?".into(), say: Say::AskWork },
        Pill { label: "Wann kommt der Zug?".into(), say: Say::AskTrain },
    ];
    pills.extend(requests.into_iter().map(|(id, tag, _)| Pill { label: request_label(tag).into(), say: Say::Request(id) }));
    pills
}

#[derive(Debug, Clone, PartialEq)]
pub enum TalkAction {
    Say(Say),
    Close,
    /// KI für Gespräche an (`true`) oder aus
    Ai(bool),
}

/// Was die Karte zur KI anbietet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiMode {
    /// abgeschaltet (`FARM_OLLAMA=""` oder `ai.json`): nichts zeigen
    Hidden,
    /// möglich, aber aus: Knopf „Mit KI reden“
    Offer,
    /// läuft; Textfeld erst, wenn bereit
    On { ready: bool },
}

/// Die untere Zeile der Karte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    None,
    /// breiter Knopf „Mit KI reden“
    Start,
    /// Textfeld und „Sagen“
    Input,
}

const AI_OFF_W: f32 = 74.0;
const AI_START_LABEL: &str = "Mit KI reden";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pill {
    pub label: String,
    pub say: Say,
}

pub struct Layout {
    pub card: Rect,
    pub close: Rect,
    /// „KI aus“ links neben dem Schließen-Knopf
    pub ai_off: Rect,
    pub portrait: Rect,
    /// Chat-Bereich (x, y, Breite, Höhe)
    pub chat: Rect,
    pub pills: Vec<Rect>,
    /// Textfeld (x, y, Breite) und Senden-Knopf, nur wenn getippt werden darf
    pub input: Option<(f32, f32, f32)>,
    pub send: Option<Rect>,
    /// breiter Knopf „Mit KI reden“, nur wenn angeboten
    pub ai_start: Option<Rect>,
}

/// Bricht `text` in Zeilen von höchstens `max_width` (gemessen mit `measure`); überlange Wörter werden getrennt.
pub fn wrap(text: &str, max_width: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_string();
        while measure(&word) > max_width && word.chars().count() > 1 {
            let mut cut = String::new();
            for c in word.chars() {
                let mut next = cut.clone();
                next.push(c);
                if measure(&next) > max_width && !cut.is_empty() {
                    break;
                }
                cut = next;
            }
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            word = word[cut.len()..].to_string();
            lines.push(cut);
        }
        let candidate = if current.is_empty() { word.clone() } else { format!("{current} {word}") };
        if measure(&candidate) <= max_width || current.is_empty() {
            current = candidate;
        } else {
            lines.push(std::mem::take(&mut current));
            current = word;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Verteilt Pillen in Zeilen innerhalb der Kartenbreite; liefert ihre Rechtecke relativ zu (x0, y0) und die Gesamthöhe.
pub fn flow_pills(widths: &[f32], x0: f32, y0: f32, inner_w: f32) -> (Vec<Rect>, f32) {
    let (mut x, mut y) = (x0, y0);
    let mut rects = Vec::new();
    for &w in widths {
        let w = w.min(inner_w);
        if x > x0 && x + w > x0 + inner_w {
            x = x0;
            y += PILL_H + PILL_GAP;
        }
        rects.push((x, y, w, PILL_H));
        x += w + PILL_GAP;
    }
    let used = if widths.is_empty() { 0.0 } else { y + PILL_H - y0 };
    (rects, used)
}

pub fn layout(origin: (f32, f32), chat_h: f32, pill_widths: &[f32], row: Row) -> Layout {
    let (x, y) = origin;
    let inner_w = CARD_W - 2.0 * S16;
    let chat = (x + S16, y + HEADER_H + PERSONA_H, inner_w, chat_h.clamp(MIN_CHAT_H, MAX_CHAT_H));
    let pills_y = chat.1 + chat.3 + S16;
    let (pills, pills_h) = flow_pills(pill_widths, x + S16, pills_y, inner_w);
    let mut bottom = pills_y + pills_h;
    let (mut input, mut send, mut ai_start) = (None, None, None);
    match row {
        Row::Input => {
            let input_y = bottom + S8 + 18.0;
            let send_w = 84.0;
            input = Some((x + S16, input_y, inner_w - send_w - S8));
            send = Some((x + S16 + inner_w - send_w, input_y, send_w, ui::TARGET_H));
            bottom = input_y + ui::TARGET_H;
        }
        Row::Start => {
            let start_y = bottom + S8;
            ai_start = Some((x + S16, start_y, inner_w, PILL_H));
            bottom = start_y + PILL_H;
        }
        Row::None => {}
    }
    let h = bottom + S16 - y;
    let close = (x + CARD_W - 40.0, y + 12.0, 28.0, 28.0);
    let ai_off = (close.0 - S8 - AI_OFF_W, close.1, AI_OFF_W, close.3);
    Layout { card: (x, y, CARD_W, h), close, ai_off, portrait: (x + S16, y + 14.0, PORTRAIT, PORTRAIT), chat, pills, input, send, ai_start }
}

fn inside(r: Rect, p: (f32, f32)) -> bool {
    p.0 >= r.0 && p.0 <= r.0 + r.2 && p.1 >= r.1 && p.1 <= r.1 + r.3
}

/// Kartenposition: unten links im Spielfeld (`area` = (x, y, Breite, Höhe)).
pub fn anchor(area: Rect, card_h: f32) -> (f32, f32) {
    (area.0 + S16, (area.1 + area.3 - card_h - S16).max(area.1 + S8))
}

/// Das Gespräch, das gerade geführt wird.
#[derive(Default)]
pub struct TalkUi {
    input: String,
    /// Nach dem Absenden soll das Feld wieder den Fokus bekommen, sobald es zu sehen ist.
    refocus: bool,
    /// Mit welcher Figur und seit wann die Karte offen ist (für das Hereingleiten)
    opened: Option<(u32, f32)>,
    /// Zeitpunkt, zu dem jede Zeile des Verlaufs erschien (für das Einblenden Zeichen für Zeichen)
    births: Vec<f32>,
}

pub struct View<'a> {
    pub agent: &'a Agent,
    pub trust: i8,
    pub lines: &'a [Line],
    pub thinking: bool,
    pub pills: Vec<Pill>,
    pub ai: AiMode,
    pub ended: bool,
    /// Status der KI zum Anzeigen (z. B. „Figuren-KI: bereit“), nur wenn eingerichtet
    pub ai_note: Option<String>,
}

fn text(s: &str, x: f32, y: f32, size: f32, c: Color, font: Option<&Font>) {
    draw_text_ex(s, x, y, TextParams { font, font_size: size as u16, color: c, ..Default::default() });
}

fn width(s: &str, size: f32, font: Option<&Font>) -> f32 {
    measure_text(s, font, size as u16, 1.0).width
}

impl TalkUi {
    pub fn new() -> Self {
        Self::default()
    }

    /// Beim Schließen der Karte: Text weg und Fokus lösen, damit Tastenkürzel wieder gelten.
    pub fn reset(&mut self, ui: &mut Ui) {
        self.input.clear();
        self.refocus = false;
        self.opened = None;
        self.births.clear();
        ui.unfocus(INPUT_ID);
    }

    /// `true`, wenn gerade im Gesprächsfeld getippt wird.
    pub fn typing(&self, ui: &Ui) -> bool {
        ui.field_has_focus(INPUT_ID)
    }

    /// Merkt sich, wann welche Zeile erschien: Antworten der Figur blenden Zeichen für Zeichen ein, Spielerzeilen sofort.
    fn track_lines(&mut self, view: &View, time: f32) {
        if self.opened.map(|(id, _)| id) != Some(view.agent.id) {
            self.opened = Some((view.agent.id, time));
            self.births.clear();
        }
        self.births.truncate(view.lines.len());
        while self.births.len() < view.lines.len() {
            let instant = view.lines[self.births.len()].who == Who::Player;
            self.births.push(if instant { time - 100.0 } else { time });
        }
    }

    /// Zeichnet die Karte und liefert Aktionen und das Kartenrechteck (damit Klicks nicht durchs Spielfeld gehen).
    pub fn frame(&mut self, ui: &mut Ui, view: &View, area: Rect, time: f32) -> (Vec<TalkAction>, Rect) {
        let (font, bold, display) = (ui.fonts.body.as_ref().cloned(), ui.fonts.bold.as_ref().cloned(), ui.fonts.display.as_ref().cloned());
        let (fb, fbold, fdisp) = (font.as_ref(), bold.as_ref(), display.as_ref());
        self.track_lines(view, time);
        let inner_w = CARD_W - 2.0 * S16;
        let measure = |s: &str| width(s, chat_style::FONT, fb);
        let chat = chat_style::chat_layout(view.lines, inner_w, &measure, MAX_CHAT_H, view.thinking);
        let mut pills = view.pills.clone();
        pills.push(Pill { label: "Tschüss".into(), say: Say::Farewell });
        let widths: Vec<f32> = pills.iter().map(|p| width(&p.label, 15.0, fbold) + 2.0 * S16).collect();
        let row = match view.ai {
            _ if view.ended => Row::None,
            AiMode::Offer => Row::Start,
            AiMode::On { ready: true } if !view.thinking => Row::Input,
            _ => Row::None,
        };
        let probe = layout((0.0, 0.0), chat.height, &widths, row);
        let slide = (1.0 - chat_style::appear(time - self.opened.map_or(time, |(_, t)| t), SLIDE_SECS)) * SLIDE_DIST;
        let base = anchor(area, probe.card.3);
        let l = layout((base.0, base.1 + slide), chat.height, &widths, row);
        let mouse = (ui.mouse.0, ui.mouse.1);
        let pressed = is_mouse_button_pressed(MouseButton::Left);
        let mut actions = Vec::new();

        let (x, y, w, h) = l.card;
        // weicher Schatten, Rand, Fläche
        ui::rounded(x - 6.0, y - 2.0, w + 12.0, h + 14.0, ui::CARD_RADIUS + 6.0, Color::new(0.0, 0.0, 0.0, 0.22));
        ui::rounded(x - 2.0, y - 2.0, w + 4.0, h + 4.0, ui::CARD_RADIUS + 2.0, rgba(color::BORDER, 0.85));
        ui::rounded(x, y, w, h, ui::CARD_RADIUS, rgba(color::BG, 0.985));

        // Kopf: Porträt, Rolle, Name, Vertrauen, KI-Status, Schließen
        let revealing = chat.bubbles.iter().any(|b| {
            b.who == Who::Agent && self.births.get(b.index).is_some_and(|birth| chat_style::chars_visible(time - birth, chat_style::reveal_speed(b.source), b.rows.iter().map(|r| r.chars().count()).sum()) < b.rows.iter().map(|r| r.chars().count()).sum())
        });
        chat_style::draw_portrait(view.agent, l.portrait, time, view.thinking, revealing);
        ui::tracked(&view.agent.role.label().to_uppercase(), x + 84.0, y + 28.0, 12.0, rgba(color::ACCENT, 1.0), fbold, 1.8);
        text(&view.agent.name, x + 84.0, y + 54.0, 26.0, rgba(color::TEXT, 1.0), fdisp);
        for i in 0..5 {
            let on = i < view.trust.max(0) as usize;
            draw_circle(x + 88.0 + i as f32 * 13.0, y + 68.0, 3.6, rgba(if on { color::ACCENT } else { color::SURFACE_HI }, 1.0));
        }
        if let AiMode::On { .. } = view.ai {
            let hot = inside(l.ai_off, mouse);
            hud::draw_bar_button(l.ai_off, "KI aus", BarState::Normal, hot, hud::Fonts { body: fb, bold: fbold });
            if pressed && hot {
                actions.push(TalkAction::Ai(false));
            }
            if let Some(note) = &view.ai_note {
                let nw = width(note, 12.0, fb);
                text(note, x + w - S16 - nw, y + 60.0, 12.0, rgba(color::MUTED, 1.0), fb);
            }
        }
        let hot_close = inside(l.close, mouse);
        hud::draw_bar_button(l.close, "×", BarState::Normal, hot_close, hud::Fonts { body: fb, bold: fbold });
        if pressed && hot_close {
            actions.push(TalkAction::Close);
        }
        // Persona
        for (i, row) in wrap(&view.agent.persona, inner_w, &|s| width(s, 14.0, fb)).iter().take(PERSONA_LINES).enumerate() {
            text(row, x + S16, y + HEADER_H + 12.0 + i as f32 * 18.0, 14.0, rgba(color::MUTED, 1.0), fb);
        }
        // Chat: neueste Nachrichten unten ausgerichtet
        let origin = (l.chat.0, l.chat.1 + (l.chat.3 - chat.height).max(0.0));
        for b in &chat.bubbles {
            let total: usize = b.rows.iter().map(|r| r.chars().count()).sum();
            let shown = if b.who == Who::Player { total } else { chat_style::chars_visible(time - self.births.get(b.index).copied().unwrap_or(0.0), chat_style::reveal_speed(b.source), total) };
            chat_style::draw_bubble(b, origin, shown, fb);
        }
        if let Some(rect) = chat.typing {
            chat_style::draw_typing(rect, origin, time);
        }
        // Schnellantworten: Fragen neutral, Bitten mit Akzent, „Tschüss“ leise
        for (pill, rect) in pills.iter().zip(&l.pills) {
            let hot = inside(*rect, mouse) && !view.thinking && !view.ended;
            let state = match pill.say {
                Say::Request(_) => BarState::Buy,
                _ => BarState::Normal,
            };
            hud::draw_bar_button(*rect, &pill.label, state, hot, hud::Fonts { body: fb, bold: fbold });
            if pressed && hot {
                actions.push(TalkAction::Say(pill.say.clone()));
            }
        }
        // „Mit KI reden“: startet die KI erst jetzt
        if let Some(rect) = l.ai_start {
            let hot = inside(rect, mouse) && !view.thinking;
            hud::draw_bar_button(rect, AI_START_LABEL, BarState::Active, hot, hud::Fonts { body: fb, bold: fbold });
            if pressed && hot {
                actions.push(TalkAction::Ai(true));
            }
        }
        // Textfeld (nur mit bereiter KI)
        if let (Some(field), Some(send)) = (l.input, l.send) {
            if self.refocus {
                ui.focus_field(INPUT_ID);
                self.refocus = false;
            }
            let was_focused = ui.field_has_focus(INPUT_ID);
            ui.text_field(INPUT_ID, "Sag etwas", &mut self.input, field, INPUT_CHARS);
            let hot = inside(send, mouse);
            hud::draw_bar_button(send, "Sagen", BarState::Active, hot, hud::Fonts { body: fb, bold: fbold });
            // Enter im Feld (das Feld verliert dabei selbst den Fokus) oder Klick auf „Sagen“
            let submit = (pressed && hot) || (was_focused && ui.enter_pressed());
            if submit && !self.input.trim().is_empty() {
                actions.push(TalkAction::Say(Say::Free(std::mem::take(&mut self.input))));
                self.refocus = true;
            }
        } else {
            ui.unfocus(INPUT_ID); // Feld ist gerade nicht zu sehen: kein versteckter Fokus, der Kürzel sperrt
        }
        (actions, l.card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    #[test]
    fn pills_start_with_the_fixed_questions_and_label_requests_by_kind() {
        use farm_folk::brain::Tag;
        let pills = pills_for(vec![("harvest@field_1".into(), Tag::Harvest, "Das Feld ernten".into()), ("sit@bench".into(), Tag::Rest, "Auf die Bank".into())]);
        let labels: Vec<&str> = pills.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, vec!["Hallo!", "Was machst du?", "Wann kommt der Zug?", "Bitte: ernten", "Bitte: ausruhen"]);
        assert_eq!(pills[3].say, Say::Request("harvest@field_1".into()));
        assert_eq!(pills_for(vec![]).len(), 3, "ohne mögliche Bitten bleiben die Fragen");
    }

    #[test]
    fn wrapping_respects_the_width_and_keeps_all_words() {
        let lines = wrap("eins zwei drei vier fünf sechs", 100.0, &chars);
        assert!(lines.iter().all(|l| chars(l) <= 100.0), "{lines:?}");
        assert_eq!(lines.join(" "), "eins zwei drei vier fünf sechs");
        assert!(wrap("", 100.0, &chars).is_empty());
    }

    #[test]
    fn a_word_longer_than_the_line_is_split_instead_of_overflowing() {
        let lines = wrap("Donaudampfschifffahrtsgesellschaft", 100.0, &chars);
        assert!(lines.len() >= 3);
        assert!(lines.iter().all(|l| chars(l) <= 100.0), "{lines:?}");
        assert_eq!(lines.concat(), "Donaudampfschifffahrtsgesellschaft");
    }

    #[test]
    fn pills_flow_into_rows_inside_the_card() {
        let widths = [120.0, 120.0, 120.0, 120.0, 90.0];
        let (rects, used) = flow_pills(&widths, 0.0, 0.0, 340.0);
        assert!(rects.iter().all(|r| r.0 >= 0.0 && r.0 + r.2 <= 340.0 + 0.01), "{rects:?}");
        assert!(rects.iter().map(|r| r.1 as i32).collect::<std::collections::BTreeSet<_>>().len() >= 2, "mehrere Zeilen");
        assert_eq!(used, rects.last().unwrap().1 + PILL_H);
        assert_eq!(flow_pills(&[], 0.0, 0.0, 340.0).1, 0.0);
    }

    #[test]
    fn everything_stays_inside_the_card_and_the_input_only_exists_when_asked() {
        let widths = [100.0, 140.0, 90.0];
        for (chat_h, row) in [(10.0, Row::None), (150.0, Row::Start), (999.0, Row::Input)] {
            let input = row == Row::Input;
            let l = layout((20.0, 100.0), chat_h, &widths, row);
            let card = l.card;
            let within = |r: Rect| r.0 >= card.0 && r.1 >= card.1 && r.0 + r.2 <= card.0 + card.2 + 0.01 && r.1 + r.3 <= card.1 + card.3 + 0.01;
            assert!(within(l.close) && within(l.chat) && within(l.portrait) && within(l.ai_off));
            assert!(l.ai_off.0 + l.ai_off.2 < l.close.0, "KI aus und Schließen überlappen nicht");
            assert_eq!(l.ai_start.is_some(), row == Row::Start);
            if let Some(start) = l.ai_start {
                assert!(within(start) && l.pills.iter().all(|p| p.1 + p.3 <= start.1), "Knopf unter den Pillen");
            }
            assert!(l.chat.3 >= MIN_CHAT_H && l.chat.3 <= MAX_CHAT_H, "Chat-Höhe begrenzt");
            assert!(l.pills.iter().all(|r| within(*r)), "{chat_h}/{row:?}");
            assert_eq!(l.input.is_some(), input);
            if let (Some(f), Some(s)) = (l.input, l.send) {
                assert!(within(s) && f.0 + f.2 < s.0, "Feld und Knopf überlappen nicht");
            }
        }
    }

    #[test]
    fn the_card_grows_with_content_and_pills_are_big_enough_to_click() {
        let small = layout((0.0, 0.0), MIN_CHAT_H, &[100.0], Row::None);
        let big = layout((0.0, 0.0), MAX_CHAT_H, &[100.0, 100.0, 100.0, 100.0], Row::Input);
        assert!(big.card.3 > small.card.3);
        assert!(small.pills.iter().all(|p| p.3 >= 32.0));
    }

    #[test]
    fn the_card_sits_bottom_left_and_never_above_the_area() {
        let area = (0.0, 100.0, 1000.0, 700.0);
        let (x, y) = anchor(area, 300.0);
        assert_eq!((x, y), (S16, 100.0 + 700.0 - 300.0 - S16));
        assert!(anchor(area, 2000.0).1 >= area.1, "zu hohe Karte rutscht nicht aus dem Bild");
    }
}
