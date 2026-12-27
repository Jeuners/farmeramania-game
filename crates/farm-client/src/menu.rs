//! Startmenü: Weiterspielen, Spielstand wählen, Online spielen. Rechts als dominantes Element die
//! lebendige Eisenbahn-Szenerie (Zug fährt), links ruhige Typografie und wenige, klare Aktionen.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use farm_core::{Catalog, GameState};
use macroquad::prelude::*;

use crate::iso::Iso;
use crate::scene::{self, Scenery};
use crate::updates::{self, State, Updates};
use crate::ui::{self, color, rgba, Kind, Ui, S16, S24, S32, S48, S64, S8, TARGET_H};

const TILE: (f32, f32) = (80.0, 40.0);
const LEAD: &str = "Eine kleine Farm auf der Eisenbahnplatte. Pflanzen, Tiere und ein Zug, der seine Runden dreht.";
const DEFAULT_SERVER: &str = "https://play.farmeramania.de";
const CARD_H: f32 = 88.0;
const VISIBLE_CARDS: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Main,
    Saves,
    Online,
    Updates,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Play(PathBuf),
    Online { url: String, name: String, invite: String },
    /// Nach einem Update: dieses Programm starten und selbst enden
    Restart(PathBuf),
    /// Seite zum freiwilligen Unterstützen im Browser öffnen
    Support,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveInfo {
    pub path: PathBuf,
    pub label: String,
    pub summary: String,
    pub layout: usize,
    /// Sekunden seit Unix-Epoche
    pub modified: u64,
}

// ---------- reine Hilfen (getestet) ----------

/// Zahl mit Tausenderpunkten, ab einer Million als „51,7 Mio.“.
pub fn short_money(centi: u64) -> String {
    let coins = centi / 100;
    if coins >= 1_000_000 {
        return format!("{} Mio.", format!("{:.1}", coins as f64 / 1_000_000.0).replace('.', ","));
    }
    let digits = coins.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Freundliche Bezeichnung für eine Spielstand-Datei.
pub fn label_for(file_name: &str) -> String {
    match file_name {
        "save.json" => "Aktueller Stand".to_string(),
        "save.import.json" => "Importierter Stand".to_string(),
        "save.vor-zonen.json" => "Sicherung vor der Zonen-Änderung".to_string(),
        name => {
            if let Some(layout) = name.strip_prefix("save.alt-layout").and_then(|r| r.strip_suffix(".json")) {
                return format!("Älterer Stand (Layout {layout})");
            }
            let stem = name.trim_end_matches(".json");
            // Neue Spiele heißen nach ihrem Beginn (die Zahl im Dateinamen ist die Unix-Zeit)
            if let Some(started) = stem.strip_prefix("save-").and_then(|d| d.parse::<u64>().ok()) {
                return format!("Spiel vom {}", german_date(started));
            }
            stem.to_string()
        }
    }
}

/// Datum (UTC) als „27.12.2026“ aus Sekunden seit 1970; Kalenderrechnung nach Howard Hinnant.
fn german_date(secs: u64) -> String {
    let z = secs / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{day}.{month}.{}", yoe + era * 400 + u64::from(month <= 2))
}

/// „vor 5 Min.“, „vor 3 Std.“, „vor 2 Tagen“ (ohne Zeitzone, nur Abstand).
pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => "gerade eben".to_string(),
        60..=3599 => format!("vor {} Min.", secs / 60),
        3600..=86_399 => format!("vor {} Std.", secs / 3600),
        _ => format!("vor {} Tagen", secs / 86_400),
    }
}

pub fn describe(state: &GameState, catalog: &Catalog) -> String {
    let objects = state.garden.plots.len() + state.other_gardens.iter().map(|g| g.plots.len()).sum::<usize>();
    format!("Level {}  ·  {} Münzen  ·  {} Objekte", state.level(catalog), short_money(state.coins), objects)
}

/// Alle Spielstände im Ordner, zuletzt benutzte zuerst. Beschädigte Dateien werden übersprungen (nie angefasst).
pub fn list_saves(dir: &Path, catalog: &Catalog) -> Vec<SaveInfo> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut saves: Vec<SaveInfo> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?.to_string();
            if !name.starts_with("save") || !name.ends_with(".json") {
                return None;
            }
            let state = farm_session::save::load(&path).ok()??;
            let modified = entry.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
            Some(SaveInfo { label: label_for(&name), summary: describe(&state, catalog), layout: state.garden.layout, modified, path })
        })
        .collect();
    saves.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
    saves
}

/// Spaltenaufteilung: asymmetrisch (Text schmal, Szenerie dominant), alles aus der Abstandsskala.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Columns {
    pub left_x: f32,
    pub left_w: f32,
    pub preview: (f32, f32, f32, f32),
}

pub fn columns(w: f32, h: f32) -> Columns {
    let left_x = (w * 0.06).clamp(S48, S64 * 1.5).round();
    let left_w = (w * 0.34).clamp(380.0, 520.0).round();
    let px = left_x + left_w + S48;
    Columns { left_x, left_w, preview: (px, S32, (w - px - S32).max(200.0), (h - 2.0 * S32).max(200.0)) }
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Umbruch ohne einsames letztes Wort: wird die letzte Zeile sehr kurz, wird die Spalte schrittweise enger.
fn wrap_pretty(text: &str, width: f32, size: f32, font: Option<&Font>) -> Vec<String> {
    let mut best = wrap(text, width, size, font);
    let mut w = width;
    while w > width * 0.7 {
        let lines = wrap(text, w, size, font);
        let last_short = lines.last().is_some_and(|l| l.chars().count() < 14) && lines.len() > 1;
        if !last_short {
            return lines;
        }
        best = lines;
        w -= 16.0;
    }
    best
}

/// Bricht Text auf Spaltenbreite um.
fn wrap(text: &str, width: f32, size: f32, font: Option<&Font>) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && measure_text(&candidate, font, size as u16, 1.0).width > width {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Kopfzeile eines Bildschirms: Eyebrow, Titel, optional ein kurzer Lead.
struct Head<'a> {
    big: bool,
    eyebrow: &'a str,
    title: &'a str,
    lead: Option<&'a str>,
}

/// So viele Spielstände passen in die freie Höhe, ohne dass „Zurück“ und die Zeile zum Scrollen darüberliegen.
fn cards_that_fit(free: f32) -> usize {
    let below = S32 + S8 + TARGET_H + S64;
    (((free - below) / (CARD_H + S16)).floor().max(1.0) as usize).min(VISIBLE_CARDS)
}

// ---------- Menü ----------

pub struct Menu {
    pub screen: Screen,
    dir: PathBuf,
    saves: Vec<SaveInfo>,
    server: String,
    name: String,
    invite: String,
    pub error: Option<String>,
    scenery: Scenery,
    people: crate::people::People,
    scroll: usize,
    hovered_layout: Option<usize>,
    /// Zeigt „Online spielen“ nur, wenn der Online-Teil eingeschaltet ist (siehe `online::enabled`).
    pub online: bool,
    pub updates: Updates,
}

impl Menu {
    pub fn new(dir: PathBuf, catalog: &Catalog, server: Option<String>) -> Self {
        Self {
            saves: list_saves(&dir, catalog),
            updates: Updates::new(&dir),
            dir,
            screen: Screen::Main,
            server: server.unwrap_or_else(|| DEFAULT_SERVER.to_string()),
            name: "Farmer".to_string(),
            invite: String::new(),
            error: None,
            scenery: Scenery::default(),
            people: crate::people::People::new(),
            scroll: 0,
            hovered_layout: None,
            online: false,
        }
    }

    pub fn refresh(&mut self, catalog: &Catalog) {
        self.saves = list_saves(&self.dir, catalog);
        self.screen = Screen::Main;
        self.scroll = 0;
    }

    pub fn show(&mut self, screen: Screen) {
        self.screen = screen;
    }

    fn new_game_path(&self) -> PathBuf {
        self.dir.join(format!("save-{}.json", unix_now()))
    }

    fn preview_layout(&self) -> usize {
        self.hovered_layout.or_else(|| self.saves.first().map(|s| s.layout)).unwrap_or(1)
    }

    /// Ein Bild des Menüs zeichnen; liefert die gewählte Aktion.
    pub fn frame(&mut self, ui: &mut Ui, catalog: &Arc<Catalog>, time: f32) -> Action {
        let (w, h) = (screen_width(), screen_height());
        clear_background(rgba(color::BG, 1.0));
        let cols = columns(w, h);
        self.draw_preview(catalog, &cols, time);
        self.hovered_layout = None;
        let action = match self.screen {
            Screen::Main => self.main_screen(ui, &cols, h),
            Screen::Saves => self.saves_screen(ui, &cols, h),
            Screen::Updates => self.updates_screen(ui, &cols, h),
            Screen::Online if self.online => self.online_screen(ui, &cols, h),
            Screen::Online => {
                self.screen = Screen::Main;
                Action::None
            }
        };
        if self.screen != Screen::Main && is_key_pressed(KeyCode::Escape) && !ui.typing() {
            self.screen = Screen::Main;
            self.error = None;
        }
        action
    }

    fn draw_preview(&mut self, catalog: &Arc<Catalog>, cols: &Columns, time: f32) {
        let layout_index = self.preview_layout();
        let Some(layout) = catalog.garden_layouts().get(layout_index) else { return };
        let scene = self.scenery.ensure(layout_index, layout);
        self.scenery.update(layout_index, get_frame_time());
        self.people.sync(layout_index, &scene, &[]);
        if let Some(train) = self.scenery.train_info(layout_index) {
            self.people.update(get_frame_time(), train);
        }
        // Die Platte darf rechts über den Fensterrand laufen: so dominiert sie als Hero-Element.
        let (px, py, pw, ph) = cols.preview;
        let view = scene::fit_view(scene.board, (px, py, pw * 1.28, ph), TILE);
        let iso = Iso { pivot: view.pivot, ..Iso::new(TILE.0, TILE.1, view.origin, view.zoom) };
        scene::set_empty_bins(self.people.empty_bins());
        scene::draw_base(&scene, &iso, time);
        let mut items = scene::scene_items(&scene, self.scenery.cars(layout_index, &[]), self.people.folk().agents().to_vec());
        items.sort_by(|a, b| iso.depth(a.pos().0, a.pos().1).total_cmp(&iso.depth(b.pos().0, b.pos().1)));
        for item in &items {
            scene::draw_item(item, &scene, &iso, time);
        }
        scene::draw_ambient(&scene, &iso, time);
        let _ = scene::light::take_glows(); // das Menü hat keine Lichtebene; Lichter verwerfen, damit die Liste nicht wächst
    }

    // --- gemeinsame Kopfzeile: Eyebrow, Titel, Lead ---

    fn header(&self, ui: &Ui, cols: &Columns, y: f32, head: Head) -> f32 {
        let Head { big, eyebrow, title, lead } = head;
        let size = if big { (screen_width() * 0.052).clamp(56.0, 88.0) } else { 44.0 };
        let mut y = y;
        ui::tracked(&eyebrow.to_uppercase(), cols.left_x, y + 14.0, 14.0, rgba(color::ACCENT, 1.0), ui.fonts.bold.as_ref(), 2.6);
        y += 14.0 + S16;
        // Überschrift: enger Zeichenabstand (-0.03em), Zeilenhöhe ~1.08
        ui::tracked(title, cols.left_x, y + size * 0.86, size, rgba(color::TEXT, 1.0), ui.fonts.display.as_ref(), -size * 0.03);
        y += size * 1.08 + S24;
        if let Some(lead) = lead {
            for line in wrap_pretty(lead, cols.left_w, 21.0, ui.fonts.body.as_ref()) {
                draw_text_ex(&line, cols.left_x, y + 17.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 21, color: rgba(color::MUTED, 1.0), ..Default::default() });
                y += 21.0 * 1.5;
            }
            y += S8;
        }
        y
    }

    fn footer(&self, ui: &Ui, cols: &Columns, h: f32, text: &str) {
        draw_text_ex(text, cols.left_x, h - S32, TextParams { font: ui.fonts.body.as_ref(), font_size: 16, color: rgba(color::MUTED, 1.0), ..Default::default() });
    }

    fn main_screen(&mut self, ui: &mut Ui, cols: &Columns, h: f32) -> Action {
        let has_saves = !self.saves.is_empty();
        let buttons = if has_saves { 5.0 } else { 3.0 } + if self.online { 1.0 } else { 0.0 };
        let block = 14.0 + S16 + (screen_width() * 0.052).clamp(56.0, 88.0) * 1.08 + S24 + 21.0 * 1.5 * 3.0 + S8 + S48 + buttons * TARGET_H + (buttons - 1.0) * S16;
        let top = ((h - block) / 2.0).max(S48);
        let mut y = self.header(ui, cols, top, Head { big: true, eyebrow: "Modelleisenbahn-Farm", title: "Farmeramania", lead: Some(LEAD) }) + S32;
        let mut action = Action::None;
        let width = cols.left_w;
        let next = |ui: &mut Ui, id: &str, label: &str, kind: Kind, y: &mut f32| {
            let clicked = ui.button(id, label, cols.left_x, *y, width, kind);
            *y += TARGET_H + S16;
            clicked
        };
        if has_saves {
            if next(ui, "continue", "Weiterspielen", Kind::Primary, &mut y) {
                action = Action::Play(self.saves[0].path.clone());
            }
            if next(ui, "saves", "Spielstand wählen", Kind::Secondary, &mut y) {
                self.screen = Screen::Saves;
            }
            if next(ui, "new", "Neues Spiel", Kind::Secondary, &mut y) {
                action = Action::Play(self.new_game_path());
            }
        } else if next(ui, "new", "Neues Spiel", Kind::Primary, &mut y) {
            action = Action::Play(self.new_game_path());
        }
        if self.online && next(ui, "online", "Online spielen", Kind::Secondary, &mut y) {
            self.screen = Screen::Online;
            self.error = None;
        }
        let state = self.updates.state();
        let news = matches!(state, State::Available(_) | State::Ready(_));
        // Zwei Nebenknöpfe nebeneinander, damit das Menü auch in kleinen Fenstern passt
        let half = (width - S16) / 2.0;
        let (full, label) = (news, updates::menu_label(self.updates.enabled(), &state));
        if ui.button("updates", &label, cols.left_x, y, if full { width } else { half }, if news { Kind::Secondary } else { Kind::Quiet }) {
            self.screen = Screen::Updates;
            self.error = None;
        }
        if !full && ui.button("support", "Unterstützen", cols.left_x + half + S16, y, half, Kind::Quiet) {
            action = Action::Support;
        }
        y += TARGET_H + S16;
        if next(ui, "quit", "Beenden", Kind::Quiet, &mut y) {
            action = Action::Quit;
        }
        if let Some(error) = &self.error {
            draw_text_ex(error, cols.left_x, y + 8.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 18, color: rgba(color::DANGER, 1.0), ..Default::default() });
        }
        self.footer(ui, cols, h, "Pfeiltasten und Enter bedienen das Menü. Im Spiel öffnet Esc es wieder.");
        action
    }

    fn saves_screen(&mut self, ui: &mut Ui, cols: &Columns, h: f32) -> Action {
        let mut y = self.header(ui, cols, S64, Head { big: false, eyebrow: "Spielstände", title: "Spielstand wählen", lead: None });
        y += S8;
        let visible = cards_that_fit(h - y);
        let mut action = Action::None;
        let wheel = mouse_wheel().1;
        if wheel < 0.0 && self.scroll + visible < self.saves.len() {
            self.scroll += 1;
        } else if wheel > 0.0 && self.scroll > 0 {
            self.scroll -= 1;
        }
        let newest_path = self.saves.first().map(|s| s.path.clone());
        let shown: Vec<SaveInfo> = self.saves.iter().skip(self.scroll).take(visible).cloned().collect();
        for (i, save) in shown.iter().enumerate() {
            let (clicked, hovering) = ui.card(&format!("save{i}"), cols.left_x, y, cols.left_w, CARD_H);
            if hovering {
                self.hovered_layout = Some(save.layout);
            }
            draw_text_ex(&save.label, cols.left_x + S24, y + S32 - 2.0, TextParams { font: ui.fonts.bold.as_ref(), font_size: 22, color: rgba(color::TEXT, 1.0), ..Default::default() });
            draw_text_ex(&save.summary, cols.left_x + S24, y + S48 + 2.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 17, color: rgba(color::MUTED, 1.0), ..Default::default() });
            let is_newest = newest_path.as_ref() == Some(&save.path);
            let when = if is_newest { format!("zuletzt · {}", ago(unix_now().saturating_sub(save.modified))) } else { ago(unix_now().saturating_sub(save.modified)) };
            draw_text_ex(&when, cols.left_x + S24, y + CARD_H - S16 + 2.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 15, color: rgba(if is_newest { color::ACCENT } else { color::MUTED }, 1.0), ..Default::default() });
            if clicked {
                action = Action::Play(save.path.clone());
            }
            y += CARD_H + S16;
        }
        if self.saves.len() > visible {
            let range = format!("{}–{} von {} (Mausrad scrollt)", self.scroll + 1, (self.scroll + visible).min(self.saves.len()), self.saves.len());
            draw_text_ex(&range, cols.left_x, y + 14.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 16, color: rgba(color::MUTED, 1.0), ..Default::default() });
            y += S32;
        }
        y += S8;
        if ui.button("back", "Zurück", cols.left_x, y.min(h - S64 - TARGET_H), cols.left_w, Kind::Secondary) {
            self.screen = Screen::Main;
        }
        action
    }

    fn updates_screen(&mut self, ui: &mut Ui, cols: &Columns, h: f32) -> Action {
        const LEAD: &str = "Eingeschaltet fragt das Spiel beim Start bei farmeramania.de nach einer neuen Fassung. Installiert wird nur, wenn du es anklickst.";
        let mut y = self.header(ui, cols, S64, Head { big: false, eyebrow: "Einstellung", title: "Updates", lead: Some(LEAD) }) + S16;
        let mut action = Action::None;
        let enabled = self.updates.enabled();
        let state = self.updates.state();
        let busy = matches!(state, State::Installing);
        let text = self.error.clone().unwrap_or_else(|| updates::status_line(enabled, &state));
        let bad = self.error.is_some() || matches!(state, State::Failed(_));
        for line in wrap_pretty(&text, cols.left_w, 19.0, ui.fonts.body.as_ref()) {
            draw_text_ex(&line, cols.left_x, y + 15.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 19, color: rgba(if bad { color::DANGER } else { color::TEXT }, 1.0), ..Default::default() });
            y += 19.0 * 1.5;
        }
        y += S24;
        let (x, w) = (cols.left_x, cols.left_w);
        match &state {
            State::Available(update) => {
                if ui.button("install", &format!("Version {} installieren", update.version), x, y, w, Kind::Primary) {
                    self.updates.install();
                }
                y += TARGET_H + S16;
            }
            State::Ready(program) => {
                if ui.button("restart", "Neu starten", x, y, w, Kind::Primary) {
                    action = Action::Restart(program.clone());
                }
                y += TARGET_H + S16;
            }
            State::Current | State::Failed(_) if enabled => {
                if ui.button("search", "Noch einmal suchen", x, y, w, Kind::Secondary) {
                    self.updates.search();
                }
                y += TARGET_H + S16;
            }
            _ => {}
        }
        // Während der Installation und danach gibt es nichts mehr umzuschalten
        if !busy && !matches!(state, State::Ready(_)) {
            let (label, kind) = if enabled { ("Suche ausschalten", Kind::Secondary) } else { ("Nach Updates suchen: einschalten", Kind::Primary) };
            if ui.button("toggle", label, x, y, w, kind) {
                self.updates.toggle();
            }
            y += TARGET_H + S16;
        }
        if ui.button("back", "Zurück", x, y.min(h - S64 - TARGET_H), w, Kind::Quiet) {
            self.screen = Screen::Main;
            self.error = None;
        }
        action
    }

    fn online_screen(&mut self, ui: &mut Ui, cols: &Columns, h: f32) -> Action {
        let mut y = self.header(
            ui,
            cols,
            S64,
            Head { big: false, eyebrow: "Mehrspieler", title: "Online spielen", lead: Some("Verbinde dich mit einem Farmeramania-Server. Das Token merkt sich der Rechner, nicht das Passwort.") },
        );
        y += S16;
        ui.text_field("server", "Server-Adresse", &mut self.server, (cols.left_x, y + S16, cols.left_w), 80);
        y += TARGET_H + S48 + S8;
        ui.text_field("name", "Dein Name", &mut self.name, (cols.left_x, y, cols.left_w), 32);
        y += TARGET_H + S32 + S8;
        ui.text_field("invite", "Einladungscode (optional)", &mut self.invite, (cols.left_x, y, cols.left_w), 20);
        y += TARGET_H + S32;
        if let Some(error) = &self.error {
            draw_text_ex(error, cols.left_x, y + 8.0, TextParams { font: ui.fonts.body.as_ref(), font_size: 18, color: rgba(color::DANGER, 1.0), ..Default::default() });
            y += S32;
        }
        let mut action = Action::None;
        if ui.button("connect", "Verbinden", cols.left_x, y, cols.left_w, Kind::Primary) {
            action = Action::Online { url: self.server.trim().to_string(), name: self.name.trim().to_string(), invite: self.invite.trim().to_string() };
        }
        y += TARGET_H + S16;
        if ui.button("back", "Zurück", cols.left_x, y.min(h - S64 - TARGET_H), cols.left_w, Kind::Secondary) {
            self.screen = Screen::Main;
            self.error = None;
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_is_short_and_german() {
        assert_eq!(short_money(0), "0");
        assert_eq!(short_money(99_99), "99");
        assert_eq!(short_money(123_456_00), "123.456");
        assert_eq!(short_money(35_070_00), "35.070");
        assert_eq!(short_money(51_661_075_13), "51,7 Mio.");
        assert_eq!(format!("{} Münzen", short_money(51_661_075_13)), "51,7 Mio. Münzen");
        assert_eq!(short_money(1_000_00), "1.000");
    }

    #[test]
    fn small_windows_show_fewer_saves_instead_of_overlapping() {
        assert_eq!(cards_that_fit(2000.0), VISIBLE_CARDS);
        assert_eq!(cards_that_fit(100.0), 1);
        let n = cards_that_fit(530.0);
        assert!(n >= 2 && n as f32 * (CARD_H + S16) + S32 + S8 + TARGET_H + S64 <= 530.0);
    }

    #[test]
    fn save_files_get_friendly_labels() {
        assert_eq!(label_for("save.json"), "Aktueller Stand");
        assert_eq!(label_for("save.import.json"), "Importierter Stand");
        assert_eq!(label_for("save.alt-layout5.json"), "Älterer Stand (Layout 5)");
        assert_eq!(label_for("save-1760000000.json"), "Spiel vom 9.10.2025");
        assert_eq!(label_for("save-1709164800.json"), "Spiel vom 29.2.2024", "Schalttag");
        assert_eq!(label_for("save-1798761600.json"), "Spiel vom 1.1.2027");
        assert_eq!(label_for("save.eigenname.json"), "save.eigenname");
    }

    #[test]
    fn relative_time_is_readable() {
        assert_eq!(ago(5), "gerade eben");
        assert_eq!(ago(120), "vor 2 Min.");
        assert_eq!(ago(7_300), "vor 2 Std.");
        assert_eq!(ago(3 * 86_400 + 5), "vor 3 Tagen");
    }

    #[test]
    fn columns_are_asymmetric_and_inside_the_window() {
        for (w, h) in [(1280.0, 720.0), (1400.0, 860.0), (1920.0, 1080.0)] {
            let c = columns(w, h);
            let (px, py, pw, ph) = c.preview;
            assert!(pw > c.left_w, "Szenerie dominiert ({pw} vs {})", c.left_w);
            assert!(px + pw <= w - S32 + 0.5 && py + ph <= h - S32 + 0.5 && py >= S32);
            assert!(c.left_x + c.left_w < px, "Spalten überlappen nicht");
        }
    }

    fn write_save(dir: &Path, name: &str, state: &GameState) {
        let json = serde_json::json!({"version": 1, "state": state});
        std::fs::write(dir.join(name), serde_json::to_vec(&json).unwrap()).unwrap();
    }

    #[test]
    fn saves_are_listed_newest_first_and_broken_files_are_skipped() {
        let catalog = Catalog::embedded().unwrap();
        let dir = tempfile::tempdir().unwrap();
        write_save(dir.path(), "save.alt-layout5.json", &GameState::new(5, 316_20));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        write_save(dir.path(), "save.json", &GameState::new_game());
        std::fs::write(dir.path().join("save.kaputt.json"), "{kaputt").unwrap();
        std::fs::write(dir.path().join("online.json"), "{}").unwrap();
        std::fs::write(dir.path().join("save.json.tmp"), "x").unwrap();

        let saves = list_saves(dir.path(), &catalog);
        assert_eq!(saves.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["Aktueller Stand", "Älterer Stand (Layout 5)"]);
        assert_eq!(saves[0].layout, 1);
        assert!(saves[0].summary.contains("Level 5") && saves[0].summary.contains("1.000 Münzen"), "{}", saves[0].summary);
        assert_eq!(std::fs::read_to_string(dir.path().join("save.kaputt.json")).unwrap(), "{kaputt", "beschädigte Datei bleibt unberührt");
    }

    #[test]
    fn a_missing_directory_gives_an_empty_list() {
        let catalog = Catalog::embedded().unwrap();
        assert!(list_saves(Path::new("/gibt/es/nicht"), &catalog).is_empty());
    }
}
