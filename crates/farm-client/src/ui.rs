//! Gestaltungsgrundlage fürs Menü (nach „Premium Web Design 2026“): warme Neutrale, höchstens drei
//! Funktionsfarben, feste Abstandsskala, Pillen-Buttons mit zurückhaltendem Hover, Tastaturbedienung.

use std::collections::HashMap;

use macroquad::prelude::*;

pub type Rgb = (f32, f32, f32);

const fn hex(h: u32) -> Rgb {
    (((h >> 16) & 0xFF) as f32 / 255.0, ((h >> 8) & 0xFF) as f32 / 255.0, (h & 0xFF) as f32 / 255.0)
}

/// Farben: Neutrale leicht warm (Stein), Marke = Waldgrün, Akzent = Bernstein (sparsam: Eyebrow, Auswahl).
pub mod color {
    use super::{hex, Rgb};

    pub const BG: Rgb = hex(0x14110E);
    pub const SURFACE: Rgb = hex(0x1E1A16);
    pub const SURFACE_HI: Rgb = hex(0x2A2520);
    pub const BORDER: Rgb = hex(0x5A5045);
    /// Fläche unter dem Zeiger (Karten, Knöpfe): heller als SURFACE_HI, gedämpfter Text bleibt lesbar.
    pub const HOVER: Rgb = hex(0x403830);
    /// Gewählte Karte: grün getönt, alle Textfarben erreichen AA.
    pub const SELECTED: Rgb = hex(0x2C432D);
    pub const TEXT: Rgb = hex(0xF4EFE7);
    pub const MUTED: Rgb = hex(0xBDB4A6);
    pub const BRAND: Rgb = hex(0x2E6B3E);
    pub const BRAND_HOVER: Rgb = hex(0x255A33);
    pub const ON_BRAND: Rgb = hex(0xF7FBF4);
    pub const ACCENT: Rgb = hex(0xE5AA3A);
    pub const DANGER: Rgb = hex(0xF0907A);
}

/// Abstandsskala in Pixeln: alle Abstände im Menü stammen aus dieser Reihe.
pub const SPACE: [f32; 9] = [4.0, 8.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0];
pub const S8: f32 = SPACE[1];
pub const S16: f32 = SPACE[2];
pub const S24: f32 = SPACE[3];
pub const S32: f32 = SPACE[4];
pub const S48: f32 = SPACE[5];
pub const S64: f32 = SPACE[6];

/// Mindesthöhe interaktiver Elemente (Touch-/Klickziel).
pub const TARGET_H: f32 = 52.0;
const _: () = assert!(TARGET_H >= 44.0, "Klickziele brauchen mindestens 44 px");
pub const CARD_RADIUS: f32 = 16.0;
/// Dauer der Hover-Übergänge (150–250 ms laut Regel).
pub const HOVER_SECS: f32 = 0.18;

pub fn rgba(c: Rgb, alpha: f32) -> Color {
    Color::new(c.0, c.1, c.2, alpha)
}

// ---------- Kontrast (WCAG) ----------

#[cfg(test)]
fn channel(v: f32) -> f32 {
    if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

#[cfg(test)]
pub fn luminance(c: Rgb) -> f32 {
    0.2126 * channel(c.0) + 0.7152 * channel(c.1) + 0.0722 * channel(c.2)
}

/// Kontrastverhältnis zweier Farben (1 bis 21).
#[cfg(test)]
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

// ---------- Bewegung ----------

/// Bewegt `current` in `duration` Sekunden linear auf `target`; ohne Bewegung (reduzierte Animation) sofort.
pub fn approach(current: f32, target: f32, dt: f32, duration: f32, reduced: bool) -> f32 {
    if reduced || duration <= 0.0 {
        return target;
    }
    let step = dt / duration;
    if target > current { (current + step).min(target) } else { (current - step).max(target) }
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

// ---------- Zeichnen ----------

pub fn pill(x: f32, y: f32, w: f32, h: f32, color: Color) {
    let r = h / 2.0;
    draw_rectangle(x + r, y, w - h, h, color);
    draw_circle(x + r, y + r, r, color);
    draw_circle(x + w - r, y + r, r, color);
}

pub fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    draw_rectangle(x + r, y, w - 2.0 * r, h, color);
    draw_rectangle(x, y + r, w, h - 2.0 * r, color);
    for (cx, cy) in [(x + r, y + r), (x + w - r, y + r), (x + r, y + h - r), (x + w - r, y + h - r)] {
        draw_circle(cx, cy, r, color);
    }
}

/// Weicher Schatten unter einer Karte oder einem Feld: nach unten versetzt, in zwei Lagen.
pub fn soft_shadow(x: f32, y: f32, w: f32, h: f32, r: f32, alpha: f32) {
    for (grow, a) in [(4.0, 0.35), (1.5, 0.55)] {
        rounded(x - grow, y - grow + 2.5, w + 2.0 * grow, h + 2.0 * grow, r + grow, Color::new(0.0, 0.0, 0.0, alpha * a));
    }
}

/// Senkrechter Verlauf über den Bereich `span` = (Start, Länge); gezeichnet wird nur `rect` = (x, y, w, h).
/// Teilstücke (etwa Kopf und Fuß einer Leiste) schließen dadurch lückenlos aneinander an.
/// macroquad kann keine Verläufe füllen, deshalb Streifen.
pub fn vgradient_span(rect: (f32, f32, f32, f32), span: (f32, f32), top: Rgb, bottom: Rgb) {
    let (x, y, w, h) = rect;
    let (y0, h0) = span;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let steps = (h / 2.0).ceil().clamp(1.0, 96.0) as usize;
    for i in 0..steps {
        let ya = y + h * i as f32 / steps as f32;
        let yb = y + h * (i + 1) as f32 / steps as f32;
        let t = ((ya + yb) / 2.0 - y0) / h0.max(1.0);
        let c = (top.0 + (bottom.0 - top.0) * t, top.1 + (bottom.1 - top.1) * t, top.2 + (bottom.2 - top.2) * t);
        draw_rectangle(x, ya, w, yb - ya + 1.0, rgba(c, 1.0));
    }
}

/// Verlauf über genau den gezeichneten Bereich.
pub fn vgradient(x: f32, y: f32, w: f32, h: f32, top: Rgb, bottom: Rgb) {
    vgradient_span((x, y, w, h), (y, h), top, bottom);
}

/// Wanderndes Glanzlicht auf einem Balken (Position 0..1, Sekunden pro Durchlauf).
pub fn shine(x: f32, y: f32, w: f32, h: f32, seconds_per_pass: f64, alpha: f32) {
    if w <= 0.0 || h <= 0.0 || alpha <= 0.0 {
        return;
    }
    let sweep = 30.0;
    let pos = ((get_time() / seconds_per_pass).fract() as f32) * (w + sweep) - sweep;
    let (l, r) = (pos.max(x), (pos + sweep).min(x + w));
    if r <= l {
        return;
    }
    let steps = 10;
    for i in 0..steps {
        let a = pos + sweep * i as f32 / steps as f32;
        let b = (pos + sweep * (i + 1) as f32 / steps as f32).min(x + w);
        if b <= l || a >= r {
            continue;
        }
        let mid = (a.max(l) + b.min(r)) / 2.0;
        let falloff = 1.0 - ((mid - (pos + sweep / 2.0)).abs() / (sweep / 2.0)).clamp(0.0, 1.0);
        draw_rectangle(a.max(l), y, (b - a).max(0.0), h, Color::new(1.0, 1.0, 1.0, alpha * falloff));
    }
}

/// Text mit Zeichenabstand (`tracking` in Pixeln, negativ = enger). Liefert die Breite.
pub fn tracked(text: &str, x: f32, y: f32, size: f32, color: Color, font: Option<&Font>, tracking: f32) -> f32 {
    let mut cursor = x;
    for ch in text.chars() {
        let s = ch.to_string();
        draw_text_ex(&s, cursor, y, TextParams { font, font_size: size as u16, color, ..Default::default() });
        cursor += measure_text(&s, font, size as u16, 1.0).width + tracking;
    }
    cursor - x
}

pub fn tracked_width(text: &str, size: f32, font: Option<&Font>, tracking: f32) -> f32 {
    text.chars().map(|c| measure_text(c.to_string(), font, size as u16, 1.0).width + tracking).sum()
}

/// Fünfzackiger Stern (die Systemschriften haben kein „★“ und zeigen sonst ein Kästchen).
pub fn star(cx: f32, cy: f32, r: f32, color: Color) {
    let point = |deg: f32, radius: f32| {
        let a = deg.to_radians();
        vec2(cx + a.cos() * radius, cy + a.sin() * radius)
    };
    let centre = vec2(cx, cy);
    for k in 0..5 {
        let tip = -90.0 + 72.0 * k as f32;
        let outer = point(tip, r);
        draw_triangle(centre, point(tip - 36.0, r * 0.45), outer, color);
        draw_triangle(centre, outer, point(tip + 36.0, r * 0.45), color);
    }
}

// ---------- Widgets ----------

pub struct Fonts {
    pub display: Option<Font>,
    pub body: Option<Font>,
    pub bold: Option<Font>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Quiet,
}

/// Zustand der Bedienoberfläche über Bilder hinweg: Hover-Animationen, Fokus, Eingabefelder.
pub struct Ui {
    pub fonts: Fonts,
    pub mouse: (f32, f32),
    pub reduced_motion: bool,
    hover: HashMap<String, f32>,
    focus: usize,
    order: Vec<String>,
    field_focus: Option<String>,
    pressed: bool,
    enter: bool,
    /// Tastaturnavigation dieses Bildes: +1 vor, -1 zurück
    nav: i32,
    last_mouse: (f32, f32),
    mouse_moved: bool,
    dt: f32,
}

impl Ui {
    pub fn new(fonts: Fonts) -> Self {
        Self {
            fonts,
            mouse: (0.0, 0.0),
            reduced_motion: std::env::var_os("FARM_REDUCED_MOTION").is_some(),
            hover: HashMap::new(),
            focus: 0,
            order: Vec::new(),
            field_focus: None,
            pressed: false,
            enter: false,
            nav: 0,
            last_mouse: (-1.0, -1.0),
            mouse_moved: false,
            dt: 0.0,
        }
    }

    /// Am Anfang jedes Bildes: Eingaben einlesen.
    pub fn begin(&mut self, mouse: (f32, f32)) {
        self.mouse_moved = mouse != self.last_mouse;
        self.last_mouse = mouse;
        self.mouse = mouse;
        self.dt = get_frame_time();
        self.pressed = is_mouse_button_pressed(MouseButton::Left);
        self.enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        self.order.clear();
        self.nav = 0;
        if self.field_focus.is_none() {
            if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::Tab) {
                self.nav = 1;
            }
            if is_key_pressed(KeyCode::Up) {
                self.nav = -1;
            }
        }
    }

    /// Am Ende des Bildes: Fokus auf die vorhandene Zahl Elemente begrenzen.
    pub fn end(&mut self) {
        let n = self.order.len() as i32;
        if n > 0 {
            self.focus = (self.focus as i32 + self.nav).rem_euclid(n) as usize;
        }
    }

    fn hover_amount(&mut self, id: &str, hovered: bool) -> f32 {
        let value = self.hover.entry(id.to_string()).or_insert(0.0);
        *value = approach(*value, if hovered { 1.0 } else { 0.0 }, self.dt, HOVER_SECS, self.reduced_motion);
        ease_out(*value)
    }

    fn register(&mut self, id: &str) -> bool {
        self.order.push(id.to_string());
        self.order.len() - 1 == self.focus && self.field_focus.is_none()
    }

    /// Pillen-Button; `true`, wenn geklickt (Maus oder Enter auf dem fokussierten Button).
    pub fn button(&mut self, id: &str, label: &str, x: f32, y: f32, w: f32, kind: Kind) -> bool {
        let h = TARGET_H;
        let inside = self.mouse.0 >= x && self.mouse.0 <= x + w && self.mouse.1 >= y && self.mouse.1 <= y + h;
        let mut focused = self.register(id);
        if inside && (self.pressed || self.mouse_moved) {
            self.focus = self.order.len() - 1;
            focused = self.field_focus.is_none();
        }
        let amount = self.hover_amount(id, inside || focused);
        let y = y - 2.0 * amount; // leichtes Anheben statt Skalieren
        if focused {
            // Fokusring (Akzent) als 3 px Kontur: zuerst gemalt, der Button liegt darüber
            pill(x - 3.0, y - 3.0, w + 6.0, h + 6.0, rgba(color::ACCENT, 0.95));
        }
        // Schatten wächst beim Hover (nur beim primären Button)
        if kind == Kind::Primary {
            for (grow, alpha) in [(10.0, 0.10), (5.0, 0.14)] {
                let g = grow * (0.6 + 0.4 * amount);
                pill(x - g / 2.0, y + 6.0, w + g, h, Color::new(0.0, 0.0, 0.0, alpha));
            }
        }
        match kind {
            Kind::Primary => {
                let fill = mix(color::BRAND, color::BRAND_HOVER, amount);
                pill(x, y, w, h, rgba(fill, 1.0));
            }
            Kind::Secondary => {
                let border = mix(color::BORDER, color::TEXT, amount);
                pill(x, y, w, h, rgba(border, 1.0));
                pill(x + 2.0, y + 2.0, w - 4.0, h - 4.0, rgba(mix(color::BG, color::SURFACE_HI, amount), 1.0));
            }
            // Ohne eigene Fläche läge die Schrift direkt auf dem gelben Fokusring
            Kind::Quiet if focused => pill(x, y, w, h, rgba(color::SURFACE_HI, 1.0)),
            Kind::Quiet => {}
        }
        let text_color = match kind {
            Kind::Primary => color::ON_BRAND,
            Kind::Secondary => color::TEXT,
            Kind::Quiet => mix(color::MUTED, color::TEXT, amount),
        };
        let size = 20.0;
        let width = tracked_width(label, size, self.fonts.bold.as_ref(), 0.2);
        tracked(label, x + (w - width) / 2.0, y + h / 2.0 + size * 0.34, size, rgba(text_color, 1.0), self.fonts.bold.as_ref(), 0.2);
        (inside && self.pressed) || (focused && self.enter)
    }

    /// Klickbare Karte (z. B. ein Spielstand); gibt (angeklickt, schwebt) zurück.
    pub fn card(&mut self, id: &str, x: f32, y: f32, w: f32, h: f32) -> (bool, bool) {
        let inside = self.mouse.0 >= x && self.mouse.0 <= x + w && self.mouse.1 >= y && self.mouse.1 <= y + h;
        let mut focused = self.register(id);
        if inside && (self.pressed || self.mouse_moved) {
            self.focus = self.order.len() - 1;
            focused = true;
        }
        let amount = self.hover_amount(id, inside || focused);
        let y = y - 2.0 * amount;
        if focused {
            rounded(x - 3.0, y - 3.0, w + 6.0, h + 6.0, CARD_RADIUS + 3.0, rgba(color::ACCENT, 0.95));
        }
        rounded(x, y + 4.0 * amount, w, h, CARD_RADIUS, Color::new(0.0, 0.0, 0.0, 0.10 + 0.12 * amount));
        rounded(x, y, w, h, CARD_RADIUS, rgba(mix(color::BORDER, color::TEXT, amount * 0.6), 1.0));
        rounded(x + 1.5, y + 1.5, w - 3.0, h - 3.0, CARD_RADIUS - 1.5, rgba(mix(color::SURFACE, color::SURFACE_HI, amount), 1.0));
        ((inside && self.pressed) || (focused && self.enter), inside || focused)
    }

    /// Einzeiliges Textfeld. Tippen ändert `value`; Klick setzt den Fokus.
    /// `rect` = (x, y, Breite); die Höhe ist `TARGET_H`.
    pub fn text_field(&mut self, id: &str, label: &str, value: &mut String, rect: (f32, f32, f32), max_chars: usize) {
        let (x, y, w) = rect;
        let h = TARGET_H;
        let inside = self.mouse.0 >= x && self.mouse.0 <= x + w && self.mouse.1 >= y && self.mouse.1 <= y + h;
        if inside && self.pressed {
            self.field_focus = Some(id.to_string());
        } else if self.pressed && self.field_focus.as_deref() == Some(id) {
            self.field_focus = None;
        }
        let focused = self.field_focus.as_deref() == Some(id);
        if focused {
            while let Some(ch) = get_char_pressed() {
                if !ch.is_control() && value.chars().count() < max_chars {
                    value.push(ch);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                value.pop();
            }
            if is_key_pressed(KeyCode::Escape) || self.enter {
                self.field_focus = None;
            }
        }
        let font = self.fonts.body.as_ref();
        tracked(&label.to_uppercase(), x, y - S8, 13.0, rgba(color::MUTED, 1.0), self.fonts.bold.as_ref(), 2.0);
        rounded(x, y, w, h, 12.0, rgba(if focused { color::ACCENT } else { color::BORDER }, 1.0));
        rounded(x + 2.0, y + 2.0, w - 4.0, h - 4.0, 10.0, rgba(color::SURFACE, 1.0));
        let blink = focused && (get_time() * 1.6) as i64 % 2 == 0;
        let shown = format!("{value}{}", if blink { "|" } else { "" });
        draw_text_ex(&shown, x + S16, y + h / 2.0 + 7.0, TextParams { font, font_size: 20, color: rgba(color::TEXT, 1.0), ..Default::default() });
    }

    pub fn typing(&self) -> bool {
        self.field_focus.is_some()
    }

    /// Setzt den Fokus auf ein Textfeld (z. B. nach dem Absenden im Gespräch).
    pub fn focus_field(&mut self, id: &str) {
        self.field_focus = Some(id.to_string());
    }

    /// Wurde in diesem Bild Enter gedrückt?
    pub fn enter_pressed(&self) -> bool {
        self.enter
    }

    /// Nimmt dem Textfeld `id` den Fokus (andere Felder bleiben unberührt).
    pub fn unfocus(&mut self, id: &str) {
        if self.field_focus.as_deref() == Some(id) {
            self.field_focus = None;
        }
    }

    pub fn field_has_focus(&self, id: &str) -> bool {
        self.field_focus.as_deref() == Some(id)
    }
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_of_black_and_white_is_21() {
        assert!((contrast((0.0, 0.0, 0.0), (1.0, 1.0, 1.0)) - 21.0).abs() < 0.01);
        assert!((contrast((0.5, 0.5, 0.5), (0.5, 0.5, 0.5)) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn body_text_reaches_aaa_on_the_background() {
        assert!(contrast(color::TEXT, color::BG) >= 7.0, "{}", contrast(color::TEXT, color::BG));
        assert!(contrast(color::TEXT, color::SURFACE) >= 7.0);
        assert!(contrast(color::TEXT, color::SURFACE_HI) >= 7.0);
    }

    #[test]
    fn secondary_text_and_accents_reach_at_least_aa() {
        for (name, fg, bg) in [
            ("MUTED/BG", color::MUTED, color::BG),
            ("MUTED/SURFACE", color::MUTED, color::SURFACE),
            ("ACCENT/BG", color::ACCENT, color::BG),
            ("ACCENT/SURFACE", color::ACCENT, color::SURFACE),
            ("DANGER/BG", color::DANGER, color::BG),
            ("ON_BRAND/BRAND", color::ON_BRAND, color::BRAND),
            ("ON_BRAND/BRAND_HOVER", color::ON_BRAND, color::BRAND_HOVER),
        ] {
            assert!(contrast(fg, bg) >= 4.5, "{name}: {}", contrast(fg, bg));
        }
    }

    #[test]
    fn hovered_and_selected_surfaces_keep_all_text_colours_readable() {
        for (name, bg) in [("HOVER", color::HOVER), ("SELECTED", color::SELECTED)] {
            for (fg_name, fg) in [("TEXT", color::TEXT), ("MUTED", color::MUTED), ("ACCENT", color::ACCENT), ("DANGER", color::DANGER)] {
                assert!(contrast(fg, bg) >= 4.5, "{fg_name}/{name}: {}", contrast(fg, bg));
            }
            assert!(contrast(bg, color::SURFACE_HI) >= 1.15, "{name} muss sich von der Ruhefläche abheben");
        }
    }

    #[test]
    fn spacing_scale_is_increasing_and_targets_are_big_enough() {
        assert!(SPACE.windows(2).all(|w| w[0] < w[1]));
        assert!((0.15..=0.25).contains(&HOVER_SECS), "Übergang 150-250 ms");
    }

    #[test]
    fn approach_moves_in_time_and_stops_at_the_target() {
        let mut v = 0.0;
        for _ in 0..5 {
            v = approach(v, 1.0, 0.05, 0.2, false);
        }
        assert!((v - 1.0).abs() < 1e-5);
        assert_eq!(approach(0.3, 1.0, 0.016, 0.2, true), 1.0, "reduzierte Bewegung springt sofort");
        assert_eq!(approach(0.5, 0.0, 1.0, 0.2, false), 0.0);
    }

    #[test]
    fn easing_stays_in_range_and_is_monotonic() {
        let samples: Vec<f32> = (0..=10).map(|i| ease_out(i as f32 / 10.0)).collect();
        assert_eq!((samples[0], samples[10]), (0.0, 1.0));
        assert!(samples.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(ease_out(2.0), 1.0);
    }

    #[test]
    fn mixing_interpolates() {
        assert_eq!(mix((0.0, 0.0, 0.0), (1.0, 0.5, 0.0), 0.5), (0.5, 0.25, 0.0));
    }
}
