//! Farmaradio: spielt die Top-Liste von dillenberg.net/media im Spiel (wie der Baustein `<farma-radio>` der Website).
//! Ton und Netz laufen in einem eigenen Faden; das Spiel schickt nur Befehle und liest den Stand.
//! Bedienung rechts in der Fußzeile: zurück, Start/Pause, weiter; `P` an/aus, `N` nächster Titel, Mausrad = Lautstärke.
//! `FARM_RADIO=<Adresse>` nimmt eine andere Liste, `FARM_RADIO=""` blendet das Radio ganz aus.

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

use crate::hud::{Fonts, FOOTER_H};
use crate::ui::{self, color, rgba, S8};

pub const DEFAULT_API: &str = "https://www.dillenberg.net/media/api/charts";
/// Breite des Radios in der Fußzeile (die Tastenhilfe rückt entsprechend zusammen).
pub const WIDGET_W: f32 = 340.0;
const LIMIT: usize = 100;
const MAX_TRACK_BYTES: u64 = 64 * 1024 * 1024;
const FADE_IN: Duration = Duration::from_millis(1500);
const VOLUME_STEP: f32 = 0.1;

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub rank: u32,
    pub title: String,
    pub audio: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Off,
    Loading,
    Playing,
    Paused,
    Failed,
}

#[derive(Debug, Clone)]
pub struct Status {
    pub phase: Phase,
    pub rank: u32,
    pub title: String,
    /// Kurzer Hinweis bei Fehlern („Radio gerade nicht erreichbar“).
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Prefs {
    on: bool,
    volume: f32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { on: false, volume: 0.6 }
    }
}

enum Cmd {
    Toggle,
    Next,
    Prev,
    Volume(f32),
}

/// Absolute Adresse eines Titels: `/media/audio/…` hängt am Ursprung der Liste.
pub fn absolute(url: &str, api: &str) -> Option<String> {
    if url.starts_with("https://") || url.starts_with("http://") {
        return Some(url.to_string());
    }
    let rest = url.strip_prefix('/')?;
    let scheme_end = api.find("://")? + 3;
    let host_end = api[scheme_end..].find('/').map_or(api.len(), |i| scheme_end + i);
    Some(format!("{}/{rest}", &api[..host_end]))
}

/// Liest die Liste der Charts: `{ entries: [...] }` oder ein bloßes Feld; Einträge ohne Ton fallen weg.
pub fn parse_charts(json: &str, api: &str) -> Vec<Track> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let entries = match &value {
        serde_json::Value::Array(a) => a.clone(),
        v => v.get("entries").or_else(|| v.get("clips")).and_then(|e| e.as_array()).cloned().unwrap_or_default(),
    };
    entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let audio = absolute(e.get("audio")?.as_str()?, api)?;
            let title = e.get("title").and_then(|t| t.as_str()).unwrap_or("Ohne Titel").trim().to_string();
            let rank = e.get("rank").and_then(serde_json::Value::as_u64).map_or(i as u32 + 1, |r| r as u32);
            Some(Track { rank, title, audio })
        })
        .take(LIMIT)
        .collect()
}

pub struct Radio {
    api: Option<String>,
    prefs_path: PathBuf,
    prefs: Prefs,
    tx: Option<Sender<Cmd>>,
    status: Arc<Mutex<Status>>,
}

impl Radio {
    /// `prefs_path`: kleine Datei, die sich „an“ und die Lautstärke merkt. War das Radio zuletzt an, startet es gleich.
    pub fn new(prefs_path: PathBuf) -> Self {
        let api = match std::env::var("FARM_RADIO") {
            Ok(v) if v.trim().is_empty() => None,
            Ok(v) => Some(v.trim().to_string()),
            Err(_) => Some(DEFAULT_API.to_string()),
        };
        let prefs = std::fs::read_to_string(&prefs_path).ok().and_then(|s| serde_json::from_str::<Prefs>(&s).ok()).unwrap_or_default();
        let status = Arc::new(Mutex::new(Status { phase: Phase::Off, rank: 0, title: String::new(), note: String::new() }));
        let mut radio = Radio { api, prefs_path, prefs, tx: None, status };
        if radio.prefs.on && radio.api.is_some() && std::env::var_os("FARM_RECORD").is_none() {
            radio.toggle();
        }
        radio
    }

    pub fn enabled(&self) -> bool {
        self.api.is_some()
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or(Status { phase: Phase::Failed, rank: 0, title: String::new(), note: String::new() })
    }

    pub fn volume(&self) -> f32 {
        self.prefs.volume
    }

    fn send(&mut self, cmd: Cmd) {
        let Some(api) = self.api.clone() else { return };
        if self.tx.is_none() {
            let (tx, rx) = mpsc::channel();
            let status = Arc::clone(&self.status);
            let volume = self.prefs.volume;
            if thread::Builder::new().name("farmaradio".into()).spawn(move || run(&api, volume, &rx, &status)).is_err() {
                return;
            }
            self.tx = Some(tx);
        }
        if let Some(tx) = &self.tx {
            if tx.send(cmd).is_err() {
                self.tx = None; // Faden ist weg: beim nächsten Befehl neu starten
            }
        }
    }

    /// An/aus (beim ersten Mal lädt es die Liste und den ersten Titel).
    pub fn toggle(&mut self) {
        let playing = matches!(self.status().phase, Phase::Playing | Phase::Loading);
        self.prefs.on = !playing;
        self.save();
        self.send(Cmd::Toggle);
    }

    pub fn next(&mut self) {
        self.send(Cmd::Next);
    }

    pub fn prev(&mut self) {
        self.send(Cmd::Prev);
    }

    pub fn nudge_volume(&mut self, up: bool) {
        let step = if up { VOLUME_STEP } else { -VOLUME_STEP };
        self.prefs.volume = ((self.prefs.volume + step) * 10.0).round().clamp(0.0, 10.0) / 10.0;
        self.save();
        if self.tx.is_some() {
            self.send(Cmd::Volume(self.prefs.volume));
        }
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_vec(&self.prefs) {
            let _ = std::fs::write(&self.prefs_path, json);
        }
    }
}

fn set(status: &Mutex<Status>, f: impl FnOnce(&mut Status)) {
    if let Ok(mut s) = status.lock() {
        f(&mut s);
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into()
}

fn fetch_list(api: &str) -> Result<Vec<Track>, String> {
    let mut res = agent(Duration::from_secs(15)).get(api).header("accept", "application/json").call().map_err(|e| e.to_string())?;
    let body = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let tracks = parse_charts(&body, api);
    if tracks.is_empty() {
        return Err("keine Titel".into());
    }
    Ok(tracks)
}

fn fetch_track(url: &str) -> Result<Vec<u8>, String> {
    let mut res = agent(Duration::from_secs(90)).get(url).call().map_err(|e| e.to_string())?;
    res.body_mut().with_config().limit(MAX_TRACK_BYTES).read_to_vec().map_err(|e| e.to_string())
}

type Prefetch = (usize, thread::JoinHandle<Result<Vec<u8>, String>>);

fn prefetch(tracks: &[Track], index: usize) -> Option<Prefetch> {
    let url = tracks.get(index)?.audio.clone();
    thread::Builder::new().name("farmaradio-laden".into()).spawn(move || fetch_track(&url)).ok().map(|h| (index, h))
}

/// Der Radio-Faden: hält Tonausgang und Liste, spielt Titel nacheinander, lädt den nächsten schon vor.
fn run(api: &str, volume: f32, rx: &Receiver<Cmd>, status: &Mutex<Status>) {
    use rodio::Source;

    let fail = |note: &str| set(status, |s| { s.phase = Phase::Failed; s.note = note.to_string(); });
    let mut sink = match rodio::DeviceSinkBuilder::open_default_sink() {
        Ok(sink) => sink,
        Err(e) => {
            eprintln!("Farmaradio: kein Tonausgang ({e})");
            return fail("Kein Tonausgang gefunden");
        }
    };
    sink.log_on_drop(false);
    let player = rodio::Player::connect_new(sink.mixer());
    player.set_volume(volume);

    let mut tracks: Vec<Track> = Vec::new();
    let mut index = 0usize;
    let mut want_play = false;
    let mut loaded = false; // ein Titel steckt im Player
    let mut ahead: Option<Prefetch> = None;

    loop {
        let cmd = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut jump: Option<isize> = None;
        match cmd {
            Some(Cmd::Toggle) => {
                want_play = !want_play;
                if want_play && loaded {
                    player.play();
                    set(status, |s| s.phase = Phase::Playing);
                } else if !want_play {
                    player.pause();
                    set(status, |s| s.phase = if loaded { Phase::Paused } else { Phase::Off });
                }
            }
            Some(Cmd::Next) => jump = Some(1),
            Some(Cmd::Prev) => jump = Some(if player.get_pos() > Duration::from_secs(3) { 0 } else { -1 }),
            Some(Cmd::Volume(v)) => player.set_volume(v),
            None => {}
        }
        if !want_play && jump.is_none() {
            continue;
        }
        if tracks.is_empty() {
            set(status, |s| { s.phase = Phase::Loading; s.note.clear(); });
            match fetch_list(api) {
                Ok(t) => tracks = t,
                Err(e) => {
                    eprintln!("Farmaradio: Liste nicht geladen ({e})");
                    want_play = false;
                    fail("Radio gerade nicht erreichbar");
                    continue;
                }
            }
        }
        let n = tracks.len() as isize;
        let finished = loaded && player.empty();
        if let Some(step) = jump {
            want_play = true;
            if step == 0 && loaded && !player.empty() && player.try_seek(Duration::ZERO).is_ok() {
                player.play();
                set(status, |s| s.phase = Phase::Playing);
                continue; // zurück an den Anfang, ohne neu zu laden
            }
            if loaded || step != 0 {
                index = (index as isize + step).rem_euclid(n) as usize;
            }
        } else if finished {
            index = (index + 1) % tracks.len();
        } else if loaded {
            continue; // läuft
        }
        // Titel `index` holen (vorgeladen oder jetzt) und abspielen
        let track = tracks[index].clone();
        set(status, |s| { s.phase = Phase::Loading; s.rank = track.rank; s.title = track.title.clone(); s.note.clear(); });
        player.clear();
        loaded = false;
        let bytes = match ahead.take() {
            Some((i, handle)) if i == index => handle.join().unwrap_or_else(|_| Err("Ladefaden abgebrochen".into())),
            _ => fetch_track(&track.audio),
        };
        let decoded = bytes.and_then(|b| {
            let len = b.len() as u64;
            rodio::Decoder::builder().with_data(Cursor::new(b)).with_byte_len(len).with_hint("m4a").build().map_err(|e| e.to_string())
        });
        match decoded {
            Ok(source) => {
                player.append(source.fade_in(FADE_IN));
                player.play();
                loaded = true;
                set(status, |s| s.phase = Phase::Playing);
                ahead = prefetch(&tracks, (index + 1) % tracks.len());
            }
            Err(e) => {
                eprintln!("Farmaradio: Titel {} nicht spielbar ({e})", track.rank);
                set(status, |s| s.note = "Titel übersprungen".into());
                index = (index + 1) % tracks.len();
                thread::sleep(Duration::from_millis(500));
                // nächste Runde versucht den folgenden Titel
                want_play = true;
                ahead = None;
            }
        }
        // Befehle, die während des Ladens kamen, wirken in der nächsten Runde.
        if !want_play {
            player.pause();
        }
    }
}

// --- Anzeige in der Fußzeile ------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub rect: (f32, f32, f32, f32),
    pub prev: (f32, f32, f32),
    pub play: (f32, f32, f32),
    pub next: (f32, f32, f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Prev,
    Play,
    Next,
    Body,
}

/// Lage des Radios: rechts in der Fußzeile; Knöpfe als Kreise (Mitte x, Mitte y, Radius).
pub fn layout(screen_w: f32, screen_h: f32) -> Layout {
    let top = screen_h - FOOTER_H;
    let rect = (screen_w - WIDGET_W - S8, top + 4.0, WIDGET_W, FOOTER_H - 8.0);
    let cy = rect.1 + rect.3 / 2.0;
    let right = rect.0 + rect.2;
    Layout { rect, next: (right - 18.0, cy, 12.0), play: (right - 48.0, cy, 14.0), prev: (right - 78.0, cy, 12.0) }
}

pub fn hit(l: &Layout, p: (f32, f32)) -> Option<Hit> {
    let inside = |(cx, cy, r): (f32, f32, f32)| (p.0 - cx).powi(2) + (p.1 - cy).powi(2) <= (r + 3.0).powi(2);
    let (x, y, w, h) = l.rect;
    if inside(l.play) {
        Some(Hit::Play)
    } else if inside(l.prev) {
        Some(Hit::Prev)
    } else if inside(l.next) {
        Some(Hit::Next)
    } else if p.0 >= x && p.0 <= x + w && p.1 >= y && p.1 <= y + h {
        Some(Hit::Body)
    } else {
        None
    }
}

fn text(s: &str, x: f32, y: f32, size: f32, c: Color, font: Option<&Font>) {
    draw_text_ex(s, x, y, TextParams { font, font_size: size as u16, color: c, ..Default::default() });
}

fn width(s: &str, size: f32, font: Option<&Font>) -> f32 {
    measure_text(s, font, size as u16, 1.0).width
}

/// Zeile unter dem Namen: was gerade läuft.
pub fn caption(st: &Status) -> String {
    match st.phase {
        Phase::Off => "P: Musik an".into(),
        Phase::Failed => st.note.clone(),
        Phase::Loading if st.title.is_empty() => "lädt …".into(),
        _ => format!("#{} {}", st.rank, st.title),
    }
}

pub fn draw(radio: &Radio, l: &Layout, fonts: Fonts, mouse: (f32, f32), t: f32) {
    let st = radio.status();
    let (x, y, w, h) = l.rect;
    let hovered = hit(l, mouse);
    ui::rounded(x, y, w, h, 10.0, rgba(if hovered == Some(Hit::Body) { color::HOVER } else { color::SURFACE_HI }, 1.0));

    // Equalizer-Balken: tanzen, solange Musik läuft
    let on = st.phase == Phase::Playing;
    let (bx, base) = (x + 12.0, y + h - 9.0);
    for i in 0..4 {
        let phase = t * (5.0 + i as f32 * 1.7) + i as f32 * 1.3;
        let level = if on { 0.35 + 0.65 * (0.5 + 0.5 * phase.sin()) * (0.6 + 0.4 * (phase * 0.37).cos().abs()) } else { 0.18 };
        let bh = (h - 18.0) * level;
        draw_rectangle(bx + i as f32 * 5.0, base - bh, 3.0, bh, rgba(if on { color::ACCENT } else { color::MUTED }, if on { 1.0 } else { 0.6 }));
    }

    // Name und Titel
    let tx = bx + 26.0;
    let max_w = l.prev.0 - l.prev.2 - S8 - tx;
    ui::tracked("FARMARADIO", tx, y + 13.0, 10.0, rgba(color::ACCENT, 0.95), fonts.bold, 1.4);
    let cap = caption(&st);
    let (cap, size) = crate::shop::fit_text(&cap, max_w, &[14.0, 12.0], |s, z| width(s, z, fonts.body));
    let fg = if st.phase == Phase::Failed { color::DANGER } else { color::TEXT };
    text(&cap, tx, y + 27.0, size, rgba(fg, 1.0), fonts.body);
    // Lautstärke als feine Linie unter dem Namen
    let vw = width("FARMARADIO", 10.0, fonts.bold) + 14.0;
    let vx = tx + vw + 6.0;
    draw_rectangle(vx, y + 9.0, 36.0, 2.0, rgba(color::BORDER, 1.0));
    draw_rectangle(vx, y + 9.0, 36.0 * radio.volume(), 2.0, rgba(color::MUTED, 1.0));

    // Knöpfe
    let button = |(cx, cy, r): (f32, f32, f32), main: bool, hot: bool| {
        let fill = if main { if hot { color::BRAND_HOVER } else { color::BRAND } } else if hot { color::HOVER } else { color::SURFACE };
        draw_circle(cx, cy, r, rgba(fill, 1.0));
    };
    let glyph = rgba(color::TEXT, 1.0);
    button(l.prev, false, hovered == Some(Hit::Prev));
    let (px, py, _) = l.prev;
    draw_rectangle(px - 5.0, py - 4.5, 2.0, 9.0, glyph);
    draw_triangle(vec2(px + 4.0, py - 4.5), vec2(px + 4.0, py + 4.5), vec2(px - 3.0, py), glyph);
    button(l.next, false, hovered == Some(Hit::Next));
    let (nx, ny, _) = l.next;
    draw_rectangle(nx + 3.0, ny - 4.5, 2.0, 9.0, glyph);
    draw_triangle(vec2(nx - 4.0, ny - 4.5), vec2(nx - 4.0, ny + 4.5), vec2(nx + 3.0, ny), glyph);
    button(l.play, true, hovered == Some(Hit::Play));
    let (cx, cy, _) = l.play;
    let white = rgba(color::ON_BRAND, 1.0);
    match st.phase {
        Phase::Playing => {
            draw_rectangle(cx - 4.5, cy - 5.5, 3.0, 11.0, white);
            draw_rectangle(cx + 1.5, cy - 5.5, 3.0, 11.0, white);
        }
        Phase::Loading => {
            let a = t * 6.0;
            for k in 0..3 {
                let ang = a + k as f32 * 2.094;
                draw_circle(cx + 5.0 * ang.cos(), cy + 5.0 * ang.sin(), 1.6, rgba(color::ON_BRAND, 0.5 + 0.17 * k as f32));
            }
        }
        _ => draw_triangle(vec2(cx - 3.5, cy - 6.0), vec2(cx - 3.5, cy + 6.0), vec2(cx + 6.0, cy), white),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const API: &str = "https://www.dillenberg.net/media/api/charts";

    #[test]
    fn relative_audio_paths_hang_on_the_list_origin() {
        assert_eq!(absolute("/media/audio/abc", API).as_deref(), Some("https://www.dillenberg.net/media/audio/abc"));
        assert_eq!(absolute("https://cdn.example/x.m4a", API).as_deref(), Some("https://cdn.example/x.m4a"));
        assert_eq!(absolute("/a", "http://localhost:8790").as_deref(), Some("http://localhost:8790/a"));
        assert_eq!(absolute("audio/abc", API), None, "nur absolute Pfade");
    }

    #[test]
    fn charts_are_read_in_rank_order_and_entries_without_sound_drop_out() {
        let json = r#"{"handle":"x","entries":[
            {"title":"Eye Of AI","audio":"/media/audio/1","rank":1},
            {"title":"Stumm","rank":2},
            {"title":" Bauchgefühl ","audio":"/media/audio/3","rank":3}]}"#;
        let t = parse_charts(json, API);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0], Track { rank: 1, title: "Eye Of AI".into(), audio: "https://www.dillenberg.net/media/audio/1".into() });
        assert_eq!((t[1].rank, t[1].title.as_str()), (3, "Bauchgefühl"));
    }

    #[test]
    fn a_bare_array_works_and_garbage_gives_an_empty_list() {
        let t = parse_charts(r#"[{"audio":"/a"},{"audio":"/b","title":"B"}]"#, API);
        assert_eq!(t.iter().map(|t| (t.rank, t.title.as_str())).collect::<Vec<_>>(), [(1, "Ohne Titel"), (2, "B")]);
        assert!(parse_charts("<html>", API).is_empty());
        assert!(parse_charts(r#"{"entries":"nein"}"#, API).is_empty());
    }

    #[test]
    fn at_most_a_hundred_titles() {
        let many: Vec<String> = (0..150).map(|i| format!(r#"{{"audio":"/a/{i}"}}"#)).collect();
        assert_eq!(parse_charts(&format!("[{}]", many.join(",")), API).len(), LIMIT);
    }

    #[test]
    fn buttons_sit_inside_the_footer_widget_and_do_not_overlap() {
        let l = layout(1440.0, 900.0);
        let (x, y, w, h) = l.rect;
        assert!(x + w <= 1440.0 && y >= 900.0 - FOOTER_H && y + h <= 900.0);
        for (cx, cy, r) in [l.prev, l.play, l.next] {
            assert!(cx - r >= x && cx + r <= x + w && cy - r >= y && cy + r <= y + h + 0.01, "Knopf ragt heraus");
        }
        assert!(l.prev.0 + l.prev.2 < l.play.0 - l.play.2 && l.play.0 + l.play.2 < l.next.0 - l.next.2);
        assert_eq!(hit(&l, (l.play.0, l.play.1)), Some(Hit::Play));
        assert_eq!(hit(&l, (l.prev.0, l.prev.1)), Some(Hit::Prev));
        assert_eq!(hit(&l, (l.next.0, l.next.1)), Some(Hit::Next));
        assert_eq!(hit(&l, (x + 20.0, y + 10.0)), Some(Hit::Body));
        assert_eq!(hit(&l, (x - 5.0, y + 10.0)), None);
    }

    #[test]
    fn the_caption_says_what_plays_or_what_to_do() {
        let mut st = Status { phase: Phase::Off, rank: 0, title: String::new(), note: String::new() };
        assert_eq!(caption(&st), "P: Musik an");
        st.phase = Phase::Loading;
        assert_eq!(caption(&st), "lädt …");
        st = Status { phase: Phase::Playing, rank: 7, title: "Bauchgefühl".into(), note: String::new() };
        assert_eq!(caption(&st), "#7 Bauchgefühl");
        st.phase = Phase::Failed;
        st.note = "Radio gerade nicht erreichbar".into();
        assert_eq!(caption(&st), "Radio gerade nicht erreichbar");
    }
}
