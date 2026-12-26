//! Himmel, Ferne und Boden rund um die Platte: Verlauf, Sonne/Mond, Sterne, Wolken, ferne Hügel und Dunst.
//! Alles ergibt sich rein aus der Uhrzeit (kein Zustand) und wird in Bildschirmkoordinaten in das Gartenbild
//! gezeichnet — also vor der Nachbearbeitung, damit Bloom und Farbstimmung auch den Himmel treffen.
//! Die Platte selbst kommt danach darüber (`draw_base`).

use macroquad::prelude::*;

use super::light;
use super::theme::Rgb;

/// Höhe des Horizonts als Anteil der Bildhöhe.
pub const HORIZON: f32 = 0.40;
/// Streifen des Himmelsverlaufs (mehr = weicher).
const SKY_STRIPS: usize = 40;
/// Streifen des Bodens unter dem Horizont.
const GROUND_STRIPS: usize = 24;
/// Sterne über dem Horizont.
const STARS: usize = 90;
/// Wolken über der Ferne.
const CLOUDS: usize = 5;
/// Ferne Hügelzüge (hinten zuerst).
const RIDGES: usize = 3;
/// Stützpunkte je Hügelzug (dazwischen wird weich überblendet).
const RIDGE_PEAKS: usize = 14;
/// Spalten, in denen die Hügel gestreift gezeichnet werden.
const RIDGE_COLS: usize = 160;

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)] // nur für die Himmels-Tests (Helligkeit zum Vergleichen)
fn luma(c: Rgb) -> f32 {
    0.2126 * c.0 + 0.7152 * c.1 + 0.0722 * c.2
}

fn color_of(c: Rgb, alpha: f32) -> Color {
    Color::new(c.0, c.1, c.2, alpha)
}

fn hash01(seed: u32, salt: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Stützpunkte des Himmels: (Stunde, Zenit, Horizont).
const KEYS: [(f32, Rgb, Rgb); 10] = [
    (0.0, (0.03, 0.05, 0.16), (0.10, 0.15, 0.30)),
    (4.5, (0.05, 0.08, 0.22), (0.16, 0.20, 0.36)),
    (6.0, (0.30, 0.42, 0.72), (1.00, 0.62, 0.36)),
    (7.5, (0.34, 0.56, 0.88), (0.84, 0.86, 0.82)),
    (12.0, (0.30, 0.58, 0.94), (0.72, 0.86, 0.98)),
    (16.0, (0.30, 0.55, 0.92), (0.80, 0.86, 0.94)),
    (18.5, (0.36, 0.40, 0.72), (1.00, 0.52, 0.28)),
    (20.5, (0.16, 0.22, 0.48), (0.62, 0.36, 0.42)),
    (22.0, (0.03, 0.05, 0.16), (0.10, 0.15, 0.30)),
    (24.0, (0.03, 0.05, 0.16), (0.10, 0.15, 0.30)),
];

/// Bahn eines Gestirns: `t` läuft von links nach rechts, `up` ist die Höhe (0 am Horizont).
/// `None`, wenn es unter dem Horizont steht.
fn arc(hour: f32, rise: f32, span: f32) -> Option<(f32, f32)> {
    let t = (hour - rise).rem_euclid(24.0) / span;
    (t <= 1.0).then(|| (t, (std::f32::consts::PI * t).sin()))
}

/// Aussehen der Welt zu einer Uhrzeit (reine Daten, ohne Grafikzugriff).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    pub zenith: Rgb,
    pub horizon: Rgb,
    /// Ferne Hügel
    pub ridge: Rgb,
    /// Boden unmittelbar unter dem Horizont
    pub ground_far: Rgb,
    /// Boden am unteren Bildrand
    pub ground_near: Rgb,
    /// Sterne (0 = aus, 1 = voll)
    pub stars: f32,
    /// Sonne: (Anteil der Breite, Höhe 0..1 über dem Horizont)
    pub sun: Option<(f32, f32)>,
    pub moon: Option<(f32, f32)>,
    pub night: f32,
}

impl Sky {
    /// Himmel und Ferne zur Stunde `hour`; `night` kommt aus dem Tageslicht (`scene::light`).
    pub fn at(hour: f32, night: f32) -> Self {
        let h = hour.rem_euclid(24.0);
        let i = KEYS.windows(2).position(|w| h >= w[0].0 && h <= w[1].0).unwrap_or(0);
        let (a, b) = (KEYS[i], KEYS[i + 1]);
        let t = smooth(((h - a.0) / (b.0 - a.0)).clamp(0.0, 1.0));
        let zenith = mix(a.1, b.1, t);
        let horizon = mix(a.2, b.2, t);
        // Die Ferne nimmt den Horizont auf und geht ins Dunstblaue; nachts verdunkelt sie.
        let ridge = mix(mix(horizon, (0.26, 0.38, 0.46), 0.55), (0.06, 0.09, 0.17), night * 0.7);
        let ground_far = mix(mix(horizon, (0.30, 0.42, 0.28), 0.62), (0.10, 0.14, 0.22), night * 0.75);
        let ground_near = mix((0.14, 0.20, 0.13), (0.08, 0.11, 0.17), night);
        Self {
            zenith,
            horizon,
            ridge,
            ground_far,
            ground_near,
            stars: ((night - 0.25) / 0.5).clamp(0.0, 1.0),
            sun: arc(h, 6.0, 14.0),
            moon: arc(h, 18.0, 12.0),
            night,
        }
    }

    /// Wie hell das Bild oben insgesamt ist (für Tests und Abstimmung).
    #[cfg(test)]
    pub fn brightness(&self) -> f32 {
        luma(self.zenith)
    }
}

/// Zeichnet Himmel, Ferne und Boden über das ganze Bild; die Platte kommt danach darüber.
pub fn draw_world(time: f32) {
    let light = light::current();
    let sky = Sky::at(light.hour, light.night);
    let (x, y, w, h) = (0.0, 0.0, screen_width(), screen_height());
    let horizon = y + h * HORIZON;
    draw_sky(sky, (x, y, w, horizon - y));
    draw_stars(&sky, (x, y, w, horizon - y), time);
    draw_clouds(&sky, (x, y, w, horizon - y), time);
    draw_bodies(&sky, (x, y, w, horizon - y));
    draw_ridges(&sky, x, w, horizon);
    draw_ground(sky, (x, horizon, w, y + h - horizon));
}

fn draw_sky(sky: Sky, rect: (f32, f32, f32, f32)) {
    let (x, y, w, h) = rect;
    let strip = (h / SKY_STRIPS as f32).ceil().max(1.0);
    let mut sy = y;
    while sy < y + h {
        // Der Verlauf ist oben gedehnt und zieht sich zum Horizont hin zusammen.
        let t = smooth(((sy - y) / h.max(1.0)).clamp(0.0, 1.0).sqrt());
        draw_rectangle(x, sy, w, strip + 1.0, color_of(mix(sky.zenith, sky.horizon, t), 1.0));
        sy += strip;
    }
}

fn draw_stars(sky: &Sky, rect: (f32, f32, f32, f32), time: f32) {
    if sky.stars <= 0.01 {
        return;
    }
    let (x, y, w, h) = rect;
    for i in 0..STARS {
        let seed = i as u32 + 7;
        let px = x + hash01(seed, 1) * w;
        // Am Horizont ist der Himmel zu dunstig für viele Sterne.
        let share = hash01(seed, 2);
        let py = y + share * h * 0.92;
        let clear = (1.0 - share).max(0.0).sqrt();
        let twinkle = 0.6 + 0.4 * (time * (0.8 + 1.8 * hash01(seed, 3)) + 6.0 * hash01(seed, 4)).sin();
        let size = (0.9 + 1.6 * hash01(seed, 5)) * (0.6 + 0.4 * clear);
        let alpha = (sky.stars * twinkle * (0.25 + 0.75 * clear)).clamp(0.0, 1.0);
        draw_circle(px, py, size, Color::new(1.0, 1.0, 0.95, alpha));
    }
}

fn draw_clouds(sky: &Sky, rect: (f32, f32, f32, f32), time: f32) {
    let (x, y, w, h) = rect;
    let day = 1.0 - sky.night.clamp(0.0, 1.0);
    let base = mix((0.88, 0.90, 0.95), (0.26, 0.30, 0.42), sky.night);
    let alpha = 0.55 * day + 0.22 * sky.night;
    for i in 0..CLOUDS {
        let seed = 40 + i as u32;
        let speed = 5.0 + 9.0 * hash01(seed, 1);
        let span = w + 320.0;
        let cx = x - 160.0 + (hash01(seed, 2) * span + time * speed).rem_euclid(span);
        let cy = y + h * (0.16 + 0.6 * hash01(seed, 3));
        let scale = 0.7 + 0.9 * hash01(seed, 4);
        for k in 0..5 {
            let kf = k as f32 - 2.0;
            let ox = kf * 28.0 * scale;
            let oy = (hash01(seed, 6 + k) - 0.5) * 14.0 * scale;
            let radius = (34.0 - kf.abs() * 7.0) * scale;
            draw_circle(cx + ox, cy + oy, radius, color_of(base, alpha * 0.42));
        }
    }
}

/// Sonne und Mond mit weichem Lichtkegel (der Kegel geht über die Lichtebene in den Bloom).
fn draw_bodies(sky: &Sky, rect: (f32, f32, f32, f32)) {
    let (x, y, w, h) = rect;
    if let Some((t, up)) = sky.moon {
        let p = vec2(x + 60.0 + t * (w - 120.0), y + h - up * h * 0.72);
        light::push_glow(light::Glow { x: p.x, y: p.y, rx: 80.0, ry: 80.0, color: (0.72, 0.80, 1.0), strength: 0.45 * sky.night });
        draw_circle(p.x, p.y, 15.0, Color::new(0.95, 0.96, 1.0, 0.35 + 0.65 * sky.night));
        // Sichel: eine Scheibe in Himmelsfarbe schneidet den Mond an
        draw_circle(p.x + 6.0, p.y - 3.0, 13.0, color_of(sky.zenith, 0.92));
    }
    if let Some((t, up)) = sky.sun {
        let p = vec2(x + 60.0 + t * (w - 120.0), y + h - up * h * 0.80);
        // Tief stehende Sonne ist rot, hoch stehende fast weiß.
        let warm = mix((1.0, 0.42, 0.16), (1.0, 0.96, 0.86), up.clamp(0.0, 1.0));
        light::push_glow(light::Glow { x: p.x, y: p.y, rx: 140.0, ry: 140.0, color: warm, strength: 0.5 });
        draw_circle(p.x, p.y, 24.0, color_of(warm, 0.95));
    }
}

/// Ferne Hügelzüge: gestaffelte Silhouetten, spaltenweise gezeichnet (exakt, auch bei welligem Grat).
fn draw_ridges(sky: &Sky, x: f32, w: f32, horizon: f32) {
    for layer in 0..RIDGES {
        let depth = layer as f32 / RIDGES as f32; // 0 = fernste
        let seed = 200 + layer as u32;
        let height = (w * 0.045).min(130.0) * (1.0 - 0.28 * depth);
        let color = mix(sky.ridge, sky.horizon, depth * 0.35);
        let peak = |k: usize| 0.35 + 0.65 * hash01(seed, k as u32 % RIDGE_PEAKS as u32 + 1);
        let top = |col: usize| {
            let at = col as f32 / RIDGE_COLS as f32 * RIDGE_PEAKS as f32;
            let t = smooth(at.fract());
            peak(at.floor() as usize % RIDGE_PEAKS) * (1.0 - t) + peak((at.floor() as usize + 1) % RIDGE_PEAKS) * t
        };
        for col in 0..RIDGE_COLS {
            let x0 = x + w * col as f32 / RIDGE_COLS as f32;
            let x1 = x + w * (col + 1) as f32 / RIDGE_COLS as f32;
            let y = horizon - height * top(col);
            draw_rectangle(x0, y, x1 - x0 + 1.0, horizon - y + 2.0, color_of(color, 0.9));
        }
    }
    // Dunstband: der Übergang Himmel → Ferne ist weich
    let band = (horizon * 0.14).max(8.0);
    for i in 0..10 {
        let t = i as f32 / 10.0;
        draw_rectangle(x, horizon - band + t * band, w, band / 10.0 + 1.0, color_of(sky.horizon, 0.10 * (1.0 - t)));
    }
}

fn draw_ground(sky: Sky, rect: (f32, f32, f32, f32)) {
    let (x, y, w, h) = rect;
    let strip = (h / GROUND_STRIPS as f32).ceil().max(1.0);
    let mut sy = y;
    while sy < y + h {
        let t = smooth(((sy - y) / h.max(1.0)).clamp(0.0, 1.0).sqrt());
        draw_rectangle(x, sy, w, strip + 1.0, color_of(mix(sky.ground_far, sky.ground_near, t), 1.0));
        sy += strip;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_is_bright_and_midnight_is_dark() {
        let noon = Sky::at(12.0, 0.0);
        let night = Sky::at(1.0, 1.0);
        assert!(noon.brightness() > 0.3, "tagsüber heller Himmel");
        assert!(night.brightness() < 0.15, "nachts dunkler Himmel");
        assert!(night.brightness() < noon.brightness());
    }

    #[test]
    fn stars_come_out_only_at_night() {
        assert_eq!(Sky::at(12.0, 0.0).stars, 0.0);
        assert_eq!(Sky::at(13.0, 0.0).stars, 0.0);
        assert!(Sky::at(1.0, 1.0).stars > 0.9);
        let dusk = Sky::at(0.0, 0.6).stars;
        assert!(dusk > 0.0 && dusk < 1.0, "in der Dämmerung einzelne Sterne");
    }

    #[test]
    fn the_sun_stands_high_at_noon_and_is_gone_at_night() {
        assert!(Sky::at(12.0, 0.0).sun.is_some_and(|(_, up)| up > 0.9));
        assert!(Sky::at(2.0, 1.0).sun.is_none(), "nachts keine Sonne");
        assert!(Sky::at(19.0, 0.2).sun.is_some_and(|(_, up)| up < 0.5), "Abendsonne steht tief");
    }

    #[test]
    fn the_moon_shines_at_night_and_is_gone_at_noon() {
        assert!(Sky::at(0.0, 1.0).moon.is_some_and(|(_, up)| up > 0.9));
        assert!(Sky::at(12.0, 0.0).moon.is_none());
    }

    #[test]
    fn the_sun_travels_from_left_to_right() {
        let (morning, evening) = (Sky::at(7.0, 0.0).sun.unwrap().0, Sky::at(19.0, 0.1).sun.unwrap().0);
        assert!(morning < evening, "die Sonne wandert über den Himmel");
    }

    #[test]
    fn the_horizon_is_warm_at_sunset_and_cool_at_night() {
        let dusk = Sky::at(18.5, 0.25).horizon;
        let night = Sky::at(23.0, 1.0).horizon;
        assert!(dusk.0 > dusk.2, "Abendhimmel ist warm");
        assert!(night.2 > night.0, "Nachthimmel ist bläulich");
    }

    #[test]
    fn the_day_is_continuous_so_the_sky_never_jumps() {
        let mut prev = Sky::at(0.0, 0.0);
        for step in 1..=960 {
            let hour = step as f32 * 0.05;
            let next = Sky::at(hour, 0.0);
            assert!(luma(next.zenith) - luma(prev.zenith) < 0.06, "Himmelssprung bei {hour}");
            prev = next;
        }
    }

    #[test]
    fn the_ground_is_darker_than_the_horizon_at_every_hour() {
        for step in 0..48 {
            let sky = Sky::at(step as f32 * 0.5, 0.0);
            assert!(luma(sky.ground_near) <= luma(sky.ground_far) + 1e-6, "Boden wird zum Betrachter hin nicht heller");
        }
    }
}
