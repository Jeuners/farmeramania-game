//! Sonnenstrahlen über der Platte: schmale, weiche Bänder, die in Lichtrichtung über den Garten
//! ziehen. Morgens und abends am stärksten, mittags fast unsichtbar, nachts aus.
//!
//! Die Bänder liegen in Gartenkoordinaten und folgen damit der Perspektive der Platte; sie laufen
//! also nicht in die Seitenleiste. Alles ergibt sich aus der Uhrzeit (kein Zustand).

use macroquad::prelude::*;

use super::draw::{polygon, proj};
use super::light;
use super::sky::Sky;
use crate::iso::Iso;

/// So viele Strahlen ziehen über die Platte.
const RAYS: usize = 11;
/// Abschnitte je Strahl, damit die Enden weich auslaufen.
const SEGMENTS: usize = 7;

/// Kleine, feste Zufallszahl (gleiche Strahlen bei jedem Start).
fn hash01(seed: u32, salt: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Wie stark die Strahlen sind: am stärksten bei tiefer Sonne (Morgen, Abend), mittags kaum,
/// nachts gar nicht.
pub fn strength(hour: f32, night: f32) -> f32 {
    let day = (1.0 - night).clamp(0.0, 1.0);
    let grazing = Sky::at(hour, night).sun.map_or(0.0, |(_, up)| (1.0 - up).clamp(0.0, 1.0));
    (day * grazing.powf(1.4)).clamp(0.0, 1.0)
}

/// Weicher Verlauf entlang eines Strahls: an beiden Enden 0, in der Mitte 1.
pub fn fade(u: f32) -> f32 {
    (std::f32::consts::PI * u.clamp(0.0, 1.0)).sin()
}

/// Zeichnet die Strahlen über die Platte (`board` in Gartenkoordinaten).
pub fn draw_rays(iso: &Iso, board: (f32, f32, f32, f32), time: f32) {
    let light = light::current();
    let intensity = strength(light.hour, light.night);
    if intensity <= 0.02 {
        return;
    }
    let (x0, y0, x1, y1) = board;
    let (dx, dy) = light.shadow_dir; // in diese Richtung wandert das Licht
    let (px, py) = (-dy, dx); // quer dazu
    let center = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let across = (x1 - x0) + (y1 - y0) + 6.0; // quer über die ganze Platte
    let along = (x1 - x0 + y1 - y0) * 0.5 + 5.0; // halbe Länge eines Strahls
    for i in 0..RAYS {
        let seed = i as u32 + 11;
        let offset = (hash01(seed, 1) - 0.5) * across;
        let (cx, cy) = (center.0 + px * offset, center.1 + py * offset);
        let breathe = 0.55 + 0.45 * (time * (0.22 + 0.26 * hash01(seed, 2)) + 6.0 * hash01(seed, 3)).sin();
        let half = along * (0.45 + 0.5 * hash01(seed, 4));
        let width = 0.35 + 0.55 * hash01(seed, 5);
        let alpha = intensity * breathe * 0.75;
        for s in 0..SEGMENTS {
            let u = (s as f32 + 0.5) / SEGMENTS as f32;
            let t0 = -half + 2.0 * half * s as f32 / SEGMENTS as f32;
            let t1 = -half + 2.0 * half * (s + 1) as f32 / SEGMENTS as f32;
            let soft = fade(u);
            let w = width * (0.55 + 0.45 * soft); // in der Mitte etwas breiter
            // Zwei Lagen: breit und blass plus schmal und heller – so hat der Strahl weiche Ränder.
            for (narrow, part) in [(1.0, 0.4), (0.5, 0.6)] {
                let ww = w * narrow;
                let quad = [
                    proj(iso, cx + dx * t0 - px * ww, cy + dy * t0 - py * ww, 0.04),
                    proj(iso, cx + dx * t1 - px * ww, cy + dy * t1 - py * ww, 0.04),
                    proj(iso, cx + dx * t1 + px * ww, cy + dy * t1 + py * ww, 0.04),
                    proj(iso, cx + dx * t0 + px * ww, cy + dy * t0 + py * ww, 0.04),
                ];
                polygon(&quad, Color::new(1.0, 0.95, 0.78, alpha * soft * part));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_are_strongest_at_dawn_and_dusk_and_gone_at_night() {
        let (noon, evening, morning) = (strength(12.0, 0.0), strength(19.0, 0.45), strength(6.5, 0.35));
        assert!(noon < 0.02, "mittags kaum Strahlen: {noon}");
        assert!(morning > 0.3 && evening > 0.3, "{morning} / {evening}");
        assert_eq!(strength(2.0, 1.0), 0.0, "nachts keine Strahlen");
        for step in 0..480 {
            let s = strength(step as f32 * 0.05, 0.0);
            assert!((0.0..=1.0).contains(&s), "{s}");
        }
    }

    #[test]
    fn rays_fade_at_both_ends() {
        assert!(fade(0.0).abs() < 1e-6 && fade(1.0).abs() < 1e-6);
        assert!((fade(0.5) - 1.0).abs() < 1e-6);
        assert!(fade(-1.0).abs() < 1e-6 && fade(2.0).abs() < 1e-6, "außerhalb bleibt es bei 0");
    }
}
