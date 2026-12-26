//! Fenster „Dorfplatz“: Gruppenchat (Ende-zu-Ende), wer gerade da ist, Mitglieder mit Sicherheitsnummer.
//! Liegt rechts im Gartenbereich wie die Gesprächskarte links; das Spiel läuft dahinter weiter.
//! Reine Geometrie und Textaufbereitung sind testbar, das Zeichnen ist knapp gehalten.

use farm_chat::{Line, LineKind, Phase};
use macroquad::prelude::*;

use crate::hud::{self, BarState, Fonts};
use crate::modal::{inside, text, text_w, Rect};
use crate::social::{Request, Snapshot};
use crate::talk_ui::wrap;
use crate::ui::{self, color, rgba, Ui, S16, S8};

pub const INPUT_ID: &str = "dorfplatz";
const CARD_W: f32 = 420.0;
const CARD_MAX_H: f32 = 700.0;
const HEADER_H: f32 = 70.0;
const TABS_H: f32 = 40.0;
const FOOTER_H: f32 = 96.0;
const FONT: f32 = 16.0;
const ROW_H: f32 = 20.0;
const BUBBLE_PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const MEMBER_H: f32 = 58.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Chat,
    Members,
}

/// Zustand des Fensters über Bilder hinweg.
#[derive(Debug, Default)]
pub struct VillageUi {
    pub open: bool,
    pub tab: Tab,
    input: String,
    /// Wie viele Blöcke von unten übersprungen werden (Mausrad)
    scroll: usize,
    /// Bis zu welcher Nummer gelesen (None: noch nichts gesehen, beim ersten Stand setzen)
    seen: Option<u64>,
    /// Meldung wartet auf Bestätigung (Nummer der Nachricht)
    confirm_report: Option<u64>,
    /// „Neu beitreten“ wartet auf Bestätigung
    confirm_rejoin: bool,
    refocus: bool,
}

pub struct Layout {
    pub card: Rect,
    pub close: Rect,
    pub tabs: [Rect; 2],
    pub body: Rect,
    pub footer: Rect,
}

/// Karte rechts im Gartenbereich `area` (x, y, w, h).
pub fn layout(area: Rect) -> Layout {
    let w = CARD_W.min(area.2 - 2.0 * S16).max(260.0);
    let h = (area.3 - 2.0 * S16).clamp(HEADER_H + TABS_H + FOOTER_H + 80.0, CARD_MAX_H);
    let x = area.0 + area.2 - w - S16;
    let y = area.1 + S16;
    let tab_w = (w - 2.0 * S16 - S8) / 2.0;
    let tabs_y = y + HEADER_H;
    let body_y = tabs_y + TABS_H + S8;
    Layout {
        card: (x, y, w, h),
        close: (x + w - 36.0 - S16 + 4.0, y + S16, 32.0, 32.0),
        tabs: [(x + S16, tabs_y, tab_w, TABS_H - 8.0), (x + S16 + tab_w + S8, tabs_y, tab_w, TABS_H - 8.0)],
        body: (x + S16, body_y, w - 2.0 * S16, y + h - FOOTER_H - body_y),
        footer: (x + S16, y + h - FOOTER_H, w - 2.0 * S16, FOOTER_H - S16),
    }
}

/// „gerade“, „vor 5 min“, „vor 2 h“, „vor 3 T.“ (ohne Zeitzone, die kennt der Server nicht).
pub fn ago(at: u64, now: u64) -> String {
    let secs = now.saturating_sub(at);
    match secs {
        0..60 => "gerade".into(),
        60..3_600 => format!("vor {} min", secs / 60),
        3_600..86_400 => format!("vor {} h", secs / 3_600),
        _ => format!("vor {} T.", secs / 86_400),
    }
}

/// Zeichen, die die Systemschrift nicht hat (Emojis außerhalb der Grundebene), fallen weg statt als Kästchen.
pub fn displayable(text: &str) -> String {
    let kept: String = text.chars().filter(|c| u32::from(*c) <= 0xFFFF && !matches!(*c, '\u{FE0F}' | '\u{200D}')).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Ein gezeichneter Block im Verlauf (eine Zeile des Chats).
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub index: usize,
    pub rows: Vec<String>,
    pub height: f32,
}

/// Teilt den Verlauf in Blöcke mit umbrochenen Zeilen; `measure` misst Text in Pixeln.
pub fn blocks(lines: &[Line], inner_w: f32, measure: &dyn Fn(&str) -> f32) -> Vec<Block> {
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let (max_w, header) = match line.kind {
                LineKind::Chat => (inner_w * 0.82 - 2.0 * BUBBLE_PAD, 1.0),
                LineKind::Notice => (inner_w - 2.0 * BUBBLE_PAD, 1.0),
                LineKind::System => (inner_w - 2.0 * BUBBLE_PAD, 0.0),
            };
            let rows = wrap(&displayable(&line.text), max_w, measure);
            let height = (rows.len() as f32 + header) * ROW_H + 2.0 * BUBBLE_PAD - if header == 0.0 { 8.0 } else { 0.0 };
            Block { index, rows, height }
        })
        .collect()
}

/// Welche Blöcke passen von unten in die Höhe `h`, wenn `skip` Blöcke von unten übersprungen sind (neueste unten).
/// Liefert (Index in `blocks`, y-Versatz von oben) und ob es weiter oben noch mehr gibt.
pub fn visible(blocks: &[Block], h: f32, skip: usize) -> (Vec<(usize, f32)>, bool) {
    let mut out = Vec::new();
    let mut bottom = h;
    let end = blocks.len().saturating_sub(skip);
    let mut more = false;
    for (i, b) in blocks[..end].iter().enumerate().rev() {
        if bottom - b.height < 0.0 {
            more = true;
            break;
        }
        bottom -= b.height;
        out.push((i, bottom));
        bottom -= GAP;
    }
    out.reverse();
    (out, more)
}

fn status_text(snap: &Snapshot) -> Option<String> {
    if let Some(e) = &snap.error {
        return Some(e.clone());
    }
    match &snap.phase {
        Phase::Starting => Some("Verbinde mit dem Dorf …".into()),
        Phase::ChatOff => Some("Der Chat ist auf diesem Server abgeschaltet.".into()),
        Phase::Joining => Some("Warte auf Aufnahme – ein anderes Gerät im Dorf nimmt dich gleich auf.".into()),
        Phase::Removed => Some("Du wurdest vom Betreiber aus dem Dorfplatz ausgeschlossen.".into()),
        Phase::Offline(_) => Some("Dorfplatz offline – neuer Versuch in Kürze.".into()),
        Phase::Ready => None,
    }
}

/// Kleines Vorhängeschloss (Zeichen für Ende-zu-Ende).
fn lock(x: f32, y: f32, c: Color) {
    draw_rectangle(x, y + 5.0, 10.0, 8.0, c);
    draw_circle_lines(x + 5.0, y + 5.0, 3.5, 1.6, c);
}

impl VillageUi {
    /// Geöffnet auf einem Reiter (Screenshots).
    pub fn opened(open: bool, tab: Tab) -> Self {
        Self { open, tab, ..Self::default() }
    }

    pub fn typing(&self, ui: &Ui) -> bool {
        ui.field_has_focus(INPUT_ID)
    }

    pub fn toggle(&mut self, ui: &mut Ui) {
        self.open = !self.open;
        if self.open {
            self.scroll = 0;
            self.refocus = true;
        } else {
            self.close(ui);
        }
    }

    pub fn close(&mut self, ui: &mut Ui) {
        self.open = false;
        self.confirm_report = None;
        self.confirm_rejoin = false;
        ui.unfocus(INPUT_ID);
    }

    /// Ungelesene Nachrichten (fürs Abzeichen am Knopf); beim ersten Stand gilt alles Vorhandene als gelesen.
    pub fn unread(&mut self, snap: &Snapshot) -> usize {
        let seen = *self.seen.get_or_insert_with(|| snap.last_seq());
        if self.open && self.tab == Tab::Chat {
            self.seen = Some(snap.last_seq());
            return 0;
        }
        snap.unread(seen)
    }

    /// Zeichnet das Fenster und liefert Aufträge an den Hintergrund-Thread; `area` ist der Gartenbereich.
    pub fn frame(&mut self, ui: &mut Ui, snap: &Snapshot, area: Rect, news_on: bool) -> (Vec<Request>, Rect) {
        let mut requests = Vec::new();
        let (body_font, bold_font) = (ui.fonts.body.clone(), ui.fonts.bold.clone());
        let (fb, fbold) = (body_font.as_ref(), bold_font.as_ref());
        let fonts = Fonts { body: fb, bold: fbold };
        let l = layout(area);
        let mouse = ui.mouse;
        let pressed = is_mouse_button_pressed(MouseButton::Left);
        let (x, y, w, h) = l.card;

        ui::rounded(x - 6.0, y - 2.0, w + 12.0, h + 14.0, ui::CARD_RADIUS + 6.0, Color::new(0.0, 0.0, 0.0, 0.22));
        ui::rounded(x - 2.0, y - 2.0, w + 4.0, h + 4.0, ui::CARD_RADIUS + 2.0, rgba(color::BORDER, 0.85));
        ui::rounded(x, y, w, h, ui::CARD_RADIUS, rgba(color::BG, 0.985));

        // Kopf: Titel, Schloss, wer ist da
        ui::tracked("DORFPLATZ", x + S16, y + 26.0, 12.0, rgba(color::ACCENT, 1.0), fbold, 1.8);
        let online = snap.online();
        let who = if online == 1 { "1 im Dorf".to_string() } else { format!("{online} im Dorf") };
        text(&who, x + S16, y + 52.0, 22.0, rgba(color::TEXT, 1.0), fbold);
        let e2e = "Ende-zu-Ende · post-quanten";
        let ew = text_w(e2e, 13.0, fb);
        lock(x + w - S16 - 44.0 - ew - 16.0, y + 39.0, rgba(color::MUTED, 1.0));
        text(e2e, x + w - S16 - 44.0 - ew, y + 52.0, 13.0, rgba(color::MUTED, 1.0), fb);
        let hot_close = inside(l.close, mouse);
        hud::draw_bar_button(l.close, "×", BarState::Normal, hot_close, fonts);
        if pressed && hot_close {
            self.close(ui);
            return (requests, l.card);
        }

        // Reiter
        let members = format!("Mitglieder ({})", snap.members.len());
        for (i, (rect, label)) in l.tabs.iter().zip(["Chat", members.as_str()]).enumerate() {
            let tab = if i == 0 { Tab::Chat } else { Tab::Members };
            let hot = inside(*rect, mouse);
            hud::draw_bar_button(*rect, label, if self.tab == tab { BarState::Active } else { BarState::Normal }, hot, fonts);
            if pressed && hot {
                self.tab = tab;
                self.confirm_report = None;
                self.confirm_rejoin = false;
            }
        }

        match self.tab {
            Tab::Chat => self.draw_chat(ui, snap, &l, &mut requests),
            Tab::Members => self.draw_members(ui, snap, &l, news_on, &mut requests),
        }
        (requests, l.card)
    }

    fn draw_chat(&mut self, ui: &mut Ui, snap: &Snapshot, l: &Layout, requests: &mut Vec<Request>) {
        let (body_font, bold_font) = (ui.fonts.body.clone(), ui.fonts.bold.clone());
        let (fb, fbold) = (body_font.as_ref(), bold_font.as_ref());
        let fonts = Fonts { body: fb, bold: fbold };
        let mouse = ui.mouse;
        let pressed = is_mouse_button_pressed(MouseButton::Left);
        let (bx, by, bw, bh) = l.body;
        let measure = |s: &str| text_w(s, FONT, fb);
        // Verlauf mit Nachrichten, die gerade verschickt werden (grau, ohne Nummer)
        let mut lines = snap.lines.clone();
        for pending in &snap.outbox {
            lines.push(Line { seq: u64::MAX, at: snap.server_time, kind: LineKind::Chat, player: String::new(), name: "Du".into(), device: String::new(), text: pending.clone(), mine: true, cid: String::new(), signature: String::new() });
        }
        let all = blocks(&lines, bw, &measure);
        if inside(l.body, mouse) {
            let wheel = mouse_wheel().1;
            if wheel > 0.0 {
                self.scroll = (self.scroll + 1).min(all.len().saturating_sub(1));
            } else if wheel < 0.0 {
                self.scroll = self.scroll.saturating_sub(1);
            }
        }
        let (shown, more) = visible(&all, bh, self.scroll);
        if lines.is_empty() {
            let hint = "Noch ist es still im Dorf. Sag Hallo!";
            text(hint, bx + (bw - text_w(hint, 15.0, fb)) / 2.0, by + bh / 2.0, 15.0, rgba(color::MUTED, 1.0), fb);
        }
        if more {
            let hint = "▲ ältere Nachrichten (Mausrad)";
            text(hint, bx + (bw - text_w(hint, 12.0, fb)) / 2.0, by - 2.0, 12.0, rgba(color::MUTED, 0.9), fb);
        }
        for (i, top) in shown {
            let block = &all[i];
            let line = &lines[block.index];
            let y0 = by + top;
            match line.kind {
                LineKind::Chat => {
                    let widest = block.rows.iter().map(|r| measure(r)).fold(0.0, f32::max);
                    let head = if line.mine { "Du".to_string() } else { line.name.clone() };
                    let when = if line.seq == u64::MAX { "wird gesendet …".to_string() } else { ago(line.at, snap.server_time) };
                    let head_w = text_w(&head, 13.0, fbold) + 8.0 + text_w(&when, 12.0, fb);
                    let bubble_w = (widest.max(head_w) + 2.0 * BUBBLE_PAD).min(bw);
                    let x0 = if line.mine { bx + bw - bubble_w } else { bx };
                    let fill = if line.mine { color::SELECTED } else { color::SURFACE_HI };
                    ui::rounded(x0, y0, bubble_w, block.height, 12.0, rgba(fill, if line.seq == u64::MAX { 0.6 } else { 1.0 }));
                    text(&head, x0 + BUBBLE_PAD, y0 + BUBBLE_PAD + 13.0, 13.0, rgba(if line.mine { color::TEXT } else { color::ACCENT }, 1.0), fbold);
                    text(&when, x0 + BUBBLE_PAD + text_w(&head, 13.0, fbold) + 8.0, y0 + BUBBLE_PAD + 13.0, 12.0, rgba(color::MUTED, 1.0), fb);
                    for (r, row) in block.rows.iter().enumerate() {
                        text(row, x0 + BUBBLE_PAD, y0 + BUBBLE_PAD + ROW_H * (r as f32 + 1.0) + 14.0, FONT, rgba(color::TEXT, 1.0), fb);
                    }
                    // Melden: nur fremde Nachrichten, beim Darüberfahren
                    let rect = (x0, y0, bubble_w, block.height);
                    if !line.mine && inside(rect, mouse) && self.confirm_report.is_none() {
                        let label = "Melden";
                        let lw = text_w(label, 12.0, fbold) + 14.0;
                        let link = (x0 + bubble_w - lw - 4.0, y0 + 4.0, lw, 20.0);
                        let hot = inside(link, mouse);
                        ui::pill(link.0, link.1, link.2, link.3, rgba(if hot { color::HOVER } else { color::BG }, 0.95));
                        text(label, link.0 + 7.0, link.1 + 15.0, 12.0, rgba(color::DANGER, 1.0), fbold);
                        if pressed && hot {
                            self.confirm_report = Some(line.seq);
                        }
                    }
                }
                LineKind::Notice => {
                    ui::rounded(bx, y0, bw, block.height, 12.0, rgba(ui::mix(color::BG, color::ACCENT, 0.16), 1.0));
                    ui::tracked("DORF-ANZEIGE", bx + BUBBLE_PAD, y0 + BUBBLE_PAD + 12.0, 11.0, rgba(color::ACCENT, 1.0), fbold, 1.4);
                    for (r, row) in block.rows.iter().enumerate() {
                        text(row, bx + BUBBLE_PAD, y0 + BUBBLE_PAD + ROW_H * (r as f32 + 1.0) + 14.0, FONT, rgba(color::TEXT, 1.0), fb);
                    }
                }
                LineKind::System => {
                    for (r, row) in block.rows.iter().enumerate() {
                        let rw = text_w(row, 14.0, fb);
                        text(row, bx + (bw - rw) / 2.0, y0 + BUBBLE_PAD + ROW_H * r as f32 + 6.0, 14.0, rgba(color::MUTED, 1.0), fb);
                    }
                }
            }
        }

        // Fuß: Hinweis beim ersten Mal, Meldung bestätigen, Status oder Eingabe
        let (fx, fy, fw, _) = l.footer;
        if let Some(seq) = self.confirm_report {
            ui.unfocus(INPUT_ID);
            let note = "Melden? Der Text geht im Klartext an den Betreiber.";
            text(note, fx, fy + 18.0, 14.0, rgba(color::TEXT, 1.0), fb);
            let (yes, no) = ((fx, fy + 32.0, fw / 2.0 - 4.0, 36.0), (fx + fw / 2.0 + 4.0, fy + 32.0, fw / 2.0 - 4.0, 36.0));
            hud::draw_bar_button(yes, "Melden", BarState::Buy, inside(yes, mouse), fonts);
            hud::draw_bar_button(no, "Abbrechen", BarState::Normal, inside(no, mouse), fonts);
            if pressed && inside(yes, mouse) {
                requests.push(Request::Report { seq, reason: String::new() });
                self.confirm_report = None;
            } else if pressed && inside(no, mouse) {
                self.confirm_report = None;
            }
            return;
        }
        if !snap.accepted && snap.phase == Phase::Ready {
            ui.unfocus(INPUT_ID);
            for (i, row) in wrap("Alle Spieler sehen, was du hier schreibst. Ende-zu-Ende verschlüsselt, 7 Tage gespeichert.", fw, &|s| text_w(s, 14.0, fb)).iter().take(2).enumerate() {
                text(row, fx, fy + 16.0 + i as f32 * 18.0, 14.0, rgba(color::TEXT, 1.0), fb);
            }
            let ok = (fx, fy + 44.0, fw, 36.0);
            hud::draw_bar_button(ok, "Verstanden", BarState::Active, inside(ok, mouse), fonts);
            if pressed && inside(ok, mouse) {
                requests.push(Request::Accept);
                self.refocus = true;
            }
            return;
        }
        let muted = snap.muted_until.filter(|&t| t > snap.server_time);
        let status = muted.map(|t| format!("Du bist noch {} stummgeschaltet.", ago(snap.server_time, t).replace("vor ", ""))).or_else(|| status_text(snap));
        if let Some(note) = &snap.note {
            text(note, fx, fy - 4.0, 13.0, rgba(color::ACCENT, 1.0), fb);
        }
        if snap.phase != Phase::Ready || muted.is_some() {
            ui.unfocus(INPUT_ID);
            for (i, row) in wrap(&status.unwrap_or_default(), fw, &|s| text_w(s, 14.0, fb)).iter().take(3).enumerate() {
                text(row, fx, fy + 22.0 + i as f32 * 18.0, 14.0, rgba(color::MUTED, 1.0), fb);
            }
            return;
        }
        if let Some(error) = &snap.error {
            text(error, fx, fy - 4.0, 13.0, rgba(color::DANGER, 1.0), fb);
        }
        let send_w = 88.0;
        let field = (fx, fy + 22.0, fw - send_w - S8);
        let send = (fx + fw - send_w, fy + 22.0, send_w, ui::TARGET_H);
        if self.refocus {
            ui.focus_field(INPUT_ID);
            self.refocus = false;
        }
        let was_focused = ui.field_has_focus(INPUT_ID);
        let count = self.input.chars().count();
        let label = format!("Nachricht · {count}/{}", farm_session::village::MESSAGE_MAX_CHARS);
        ui.text_field(INPUT_ID, &label, &mut self.input, field, farm_session::village::MESSAGE_MAX_CHARS);
        let hot = inside(send, mouse);
        hud::draw_bar_button(send, "Senden", BarState::Active, hot, fonts);
        let submit = (pressed && hot) || (was_focused && ui.enter_pressed());
        if submit && !self.input.trim().is_empty() {
            requests.push(Request::Send(std::mem::take(&mut self.input)));
            self.scroll = 0;
            self.refocus = true;
        }
    }

    fn draw_members(&mut self, ui: &mut Ui, snap: &Snapshot, l: &Layout, news_on: bool, requests: &mut Vec<Request>) {
        ui.unfocus(INPUT_ID);
        let (body_font, bold_font) = (ui.fonts.body.clone(), ui.fonts.bold.clone());
        let (fb, fbold) = (body_font.as_ref(), bold_font.as_ref());
        let fonts = Fonts { body: fb, bold: fbold };
        let mouse = ui.mouse;
        let pressed = is_mouse_button_pressed(MouseButton::Left);
        let (bx, by, bw, bh) = l.body;
        let intro = "Sicherheitsnummern: Vergleicht sie beim Treffen oder am Telefon. Stimmen sie überein, liest niemand heimlich mit. (MLS · X25519 + ML-KEM-768 · ML-DSA-44)";
        let intro_rows = wrap(intro, bw, &|s| text_w(s, 13.0, fb));
        for (i, row) in intro_rows.iter().enumerate() {
            text(row, bx, by + 14.0 + i as f32 * 17.0, 13.0, rgba(color::MUTED, 1.0), fb);
        }
        let list_y = by + 14.0 + intro_rows.len() as f32 * 17.0 + S8;
        let fit = (((by + bh) - list_y) / MEMBER_H).floor().max(0.0) as usize;
        for (i, m) in snap.members.iter().take(fit).enumerate() {
            let y0 = list_y + i as f32 * MEMBER_H;
            ui::rounded(bx, y0, bw, MEMBER_H - 6.0, 10.0, rgba(if m.me { color::SELECTED } else { color::SURFACE_HI }, 1.0));
            draw_circle(bx + 14.0, y0 + 18.0, 4.5, rgba(if m.online { color::ACCENT } else { color::BORDER }, 1.0));
            let name = if m.me { format!("{} (du)", m.name) } else { m.name.clone() };
            text(&name, bx + 26.0, y0 + 23.0, 16.0, rgba(color::TEXT, 1.0), fbold);
            let devices = if m.devices == 1 { "1 Gerät".to_string() } else { format!("{} Geräte", m.devices) };
            let dw = text_w(&devices, 12.0, fb);
            text(&devices, bx + bw - dw - 10.0, y0 + 22.0, 12.0, rgba(color::MUTED, 1.0), fb);
            text(&m.safety_number, bx + 26.0, y0 + 44.0, 16.0, rgba(color::ACCENT, 1.0), fb);
        }
        if snap.members.len() > fit {
            text(&format!("… und {} weitere", snap.members.len() - fit), bx, by + bh - 4.0, 13.0, rgba(color::MUTED, 1.0), fb);
        }
        // Fuß: Verfahren und Reparatur
        let (fx, fy, fw, _) = l.footer;
        if self.confirm_rejoin {
            text("Neue Schlüssel erzeugen? Die anderen sehen eine Warnung.", fx, fy + 18.0, 13.0, rgba(color::TEXT, 1.0), fb);
            let (yes, no) = ((fx, fy + 32.0, fw / 2.0 - 4.0, 36.0), (fx + fw / 2.0 + 4.0, fy + 32.0, fw / 2.0 - 4.0, 36.0));
            hud::draw_bar_button(yes, "Neu beitreten", BarState::Buy, inside(yes, mouse), fonts);
            hud::draw_bar_button(no, "Abbrechen", BarState::Normal, inside(no, mouse), fonts);
            if pressed && inside(yes, mouse) {
                requests.push(Request::Rejoin);
                self.confirm_rejoin = false;
            } else if pressed && inside(no, mouse) {
                self.confirm_rejoin = false;
            }
            return;
        }
        let news = (fx, fy, fw, 34.0);
        let label = if news_on { "Meine Erfolge als Dorf-Anzeige: an" } else { "Meine Erfolge als Dorf-Anzeige: aus" };
        hud::draw_bar_button(news, label, if news_on { BarState::Active } else { BarState::Normal }, inside(news, mouse), fonts);
        if pressed && inside(news, mouse) {
            requests.push(Request::News(!news_on));
        }
        let repair = (fx, fy + 42.0, fw, 34.0);
        hud::draw_bar_button(repair, "Probleme? Neu beitreten", BarState::Normal, inside(repair, mouse), fonts);
        if pressed && inside(repair, mouse) {
            self.confirm_rejoin = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 8.0
    }

    fn line(kind: LineKind, text: &str) -> Line {
        Line { seq: 1, at: 0, kind, player: String::new(), name: "Erna".into(), device: String::new(), text: text.into(), mine: false, cid: String::new(), signature: String::new() }
    }

    #[test]
    fn the_card_stays_inside_the_garden_area() {
        for area in [(0.0, 100.0, 1600.0, 800.0), (0.0, 100.0, 700.0, 500.0), (0.0, 100.0, 300.0, 300.0)] {
            let l = layout(area);
            let (x, y, w, h) = l.card;
            assert!(x >= area.0 && x + w <= area.0 + area.2 + 0.01, "{area:?}");
            assert!(y >= area.1);
            let within = |r: Rect| r.0 >= x && r.1 >= y && r.0 + r.2 <= x + w + 0.01 && r.1 + r.3 <= y + h + 0.01;
            assert!(within(l.close) && within(l.tabs[0]) && within(l.tabs[1]) && within(l.footer), "{area:?}");
            assert!(l.body.3 > 0.0 && l.body.1 + l.body.3 <= l.footer.1 + 0.01);
        }
    }

    #[test]
    fn emojis_the_font_cannot_draw_are_left_out() {
        assert_eq!(displayable("Nachtglanz 🌙 rein"), "Nachtglanz rein");
        assert_eq!(displayable("Grüße – „ok“ ✓"), "Grüße – „ok“ ✓");
    }

    #[test]
    fn relative_times_read_naturally() {
        assert_eq!(ago(100, 130), "gerade");
        assert_eq!(ago(0, 5 * 60), "vor 5 min");
        assert_eq!(ago(0, 2 * 3_600 + 5), "vor 2 h");
        assert_eq!(ago(0, 3 * 86_400), "vor 3 T.");
        assert_eq!(ago(200, 100), "gerade", "Uhr des Servers leicht voraus");
    }

    #[test]
    fn long_messages_wrap_inside_the_bubble() {
        let long = "Wer hat noch Saatgut von der Rubinriese übrig? Ich tausche gegen Goldglanz-Rosen und Honig.";
        let b = blocks(&[line(LineKind::Chat, long)], 300.0, &measure);
        assert!(b[0].rows.len() >= 3);
        assert!(b[0].rows.iter().all(|r| measure(r) <= 300.0 * 0.82));
        assert_eq!(b[0].rows.join(" "), long);
    }

    #[test]
    fn the_newest_messages_sit_at_the_bottom_and_scrolling_reveals_older_ones() {
        let lines: Vec<Line> = (0..30).map(|i| line(LineKind::Chat, &format!("Nachricht {i}"))).collect();
        let b = blocks(&lines, 300.0, &measure);
        let (shown, more) = visible(&b, 300.0, 0);
        assert!(more, "nicht alles passt");
        assert_eq!(shown.last().unwrap().0, 29, "neueste unten");
        assert!(shown.iter().all(|(i, top)| *top >= 0.0 && top + b[*i].height <= 300.0 + 0.01));
        let (scrolled, _) = visible(&b, 300.0, 5);
        assert_eq!(scrolled.last().unwrap().0, 24);
        let (few, more) = visible(&b[..2], 300.0, 0);
        assert_eq!(few.len(), 2);
        assert!(!more);
    }

    #[test]
    fn unread_starts_at_zero_and_resets_when_the_chat_is_open() {
        let mut v = VillageUi::default();
        let mut snap = Snapshot { lines: vec![line(LineKind::Chat, "alt")], ..Snapshot::default() };
        assert_eq!(v.unread(&snap), 0, "beim Start gilt der Verlauf als gelesen");
        let mut new = line(LineKind::Chat, "neu");
        new.seq = 2;
        snap.lines.push(new);
        assert_eq!(v.unread(&snap), 1);
        v.open = true;
        assert_eq!(v.unread(&snap), 0);
        v.open = false;
        assert_eq!(v.unread(&snap), 0);
    }
}
