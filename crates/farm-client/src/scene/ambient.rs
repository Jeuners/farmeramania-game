//! Leben über dem Garten: Schmetterlinge am Tag, Glühwürmchen in der Nacht und weiche Wolkenschatten.
//! Alles ergibt sich rein aus der Zeit (kein Zustand), deterministisch je Szene.

use macroquad::prelude::*;

use super::draw::{polygon, proj};
use super::light;
use super::Scene;
use crate::iso::Iso;

const CREATURES: usize = 12;
const CLOUDS: usize = 4;
/// Staub im Sonnenlicht (nur am Tag).
const MOTES: usize = 9;

fn hash01(seed: u32, salt: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Ort (x, y) und Flughöhe des Tiers `i` zur Zeit `t`; bleibt immer innerhalb der Platte.
pub fn creature_pos(i: usize, t: f32, board: (f32, f32, f32, f32)) -> (f32, f32, f32) {
    let (x0, y0, x1, y1) = board;
    let seed = i as u32 + 1;
    let margin = 1.2;
    let (w, h) = ((x1 - x0 - 2.0 * margin).max(0.1), (y1 - y0 - 2.0 * margin).max(0.1));
    let (cx, cy) = (x0 + margin + hash01(seed, 1) * w, y0 + margin + hash01(seed, 2) * h);
    let (ax, ay) = (0.8 + 1.4 * hash01(seed, 3), 0.8 + 1.4 * hash01(seed, 4));
    let speed = 0.12 + 0.12 * hash01(seed, 5);
    let phase = hash01(seed, 6) * std::f32::consts::TAU;
    let x = (cx + (t * speed + phase).sin() * ax).clamp(x0 + 0.5, x1 - 0.5);
    let y = (cy + (t * speed * 1.37 + phase * 1.3).cos() * ay).clamp(y0 + 0.5, y1 - 0.5);
    let z = 9.0 + 5.0 * (t * 0.9 + phase).sin();
    (x, y, z)
}

pub fn draw_ambient(scene: &Scene, iso: &Iso, time: f32) {
    let night = light::current().night;
    let day = 1.0 - night.clamp(0.0, 1.0);
    for i in 0..CREATURES {
        let (x, y, z) = creature_pos(i, time, scene.board);
        let p = proj(iso, x, y, z);
        let s = iso.zoom;
        if day > 0.05 && i < CREATURES / 2 {
            // Schmetterling: zwei Flügelpaare, die schlagen
            let flap = (time * 13.0 + i as f32 * 2.0).sin().abs();
            let hue = hash01(i as u32 + 1, 9);
            let wing = if hue < 0.33 { (0.98, 0.78, 0.2) } else if hue < 0.66 { (0.95, 0.95, 0.98) } else { (0.9, 0.45, 0.6) };
            let (w, h) = (3.2 * s * (0.35 + 0.65 * flap), 2.6 * s);
            let c = Color::new(wing.0, wing.1, wing.2, 0.95 * day);
            draw_triangle(p, p + vec2(-w, -h), p + vec2(-w * 0.8, h * 0.6), c);
            draw_triangle(p, p + vec2(w, -h), p + vec2(w * 0.8, h * 0.6), c);
            draw_line(p.x, p.y - 1.2 * s, p.x, p.y + 1.6 * s, 0.9 * s, Color::new(0.15, 0.12, 0.1, day));
        } else if night > 0.15 && i >= CREATURES / 2 {
            // Glühwürmchen: weiches, pulsierendes Licht
            let pulse = 0.5 + 0.5 * (time * 2.2 + i as f32 * 1.9).sin();
            let a = night * (0.35 + 0.65 * pulse);
            light::push_glow(light::Glow { x: p.x, y: p.y, rx: 9.0 * s, ry: 9.0 * s, color: (0.8, 1.0, 0.4), strength: 0.8 * a });
            draw_circle(p.x, p.y, 1.3 * s, Color::new(1.0, 1.0, 0.8, 0.95 * a));
        }
    }
    draw_motes(scene, iso, time, day);
}

/// Staub im Sonnenlicht: feine, helle Punkte, die langsam über der Platte treiben — nur wenn die
/// Sonne scheint. Bei Nacht (und mittags in der prallen Sonne) bleibt es aus.
fn draw_motes(scene: &Scene, iso: &Iso, time: f32, day: f32) {
    let light = light::current();
    let sun = super::sky::Sky::at(light.hour, light.night).sun.map_or(0.0, |(_, up)| up.clamp(0.0, 1.0));
    if day <= 0.05 || sun <= 0.02 {
        return;
    }
    for i in 0..MOTES {
        let (x, y, z) = mote_pos(i, time, scene.board);
        let p = proj(iso, x, y, z);
        let twinkle = 0.45 + 0.55 * (time * 0.9 + i as f32 * 4.1).sin();
        let alpha = (0.10 + 0.16 * twinkle) * day * sun;
        draw_circle(p.x, p.y, (0.7 + 0.5 * twinkle) * iso.zoom, Color::new(1.0, 0.97, 0.85, alpha));
    }
}

/// Ort des Staubkorns `i` zur Zeit `t`: tief über der Platte, langsam auf und ab.
pub fn mote_pos(i: usize, t: f32, board: (f32, f32, f32, f32)) -> (f32, f32, f32) {
    let (x, y, _) = creature_pos(i + CREATURES, t * 0.4, board);
    let z = 2.5 + 8.5 * (0.5 + 0.5 * (t * 0.21 + i as f32 * 2.7).sin());
    (x, y, z)
}

/// Weiche Wolkenschatten, die langsam über die Platte ziehen (nur am Tag).
pub fn draw_cloud_shadows(scene: &Scene, iso: &Iso, time: f32) {
    let day = 1.0 - light::current().night.clamp(0.0, 1.0);
    if day < 0.1 {
        return;
    }
    let (x0, y0, x1, y1) = scene.board;
    let span = (x1 - x0) + 8.0;
    for i in 0..CLOUDS {
        let seed = 100 + i as u32;
        let speed = 0.10 + 0.06 * hash01(seed, 1);
        let x = x0 - 4.0 + (hash01(seed, 2) * span + time * speed).rem_euclid(span);
        let y = y0 + hash01(seed, 3) * (y1 - y0);
        let (rx, ry) = (2.6 + 2.2 * hash01(seed, 4), 1.6 + 1.4 * hash01(seed, 5));
        for (grow, alpha) in [(1.0, 0.045), (0.78, 0.045), (0.55, 0.05)] {
            let pts: Vec<Vec2> = (0..24)
                .map(|k| {
                    let a = std::f32::consts::TAU * k as f32 / 24.0;
                    let (px, py) = ((x + a.cos() * rx * grow).clamp(x0, x1), (y + a.sin() * ry * grow).clamp(y0, y1));
                    proj(iso, px, py, 0.2)
                })
                .collect();
            polygon(&pts, Color::new(0.02, 0.04, 0.1, alpha * day));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creatures_stay_over_the_board_at_every_time() {
        let board = (0.0, 0.0, 22.0, 18.0);
        for i in 0..CREATURES {
            for step in 0..400 {
                let (x, y, z) = creature_pos(i, step as f32 * 3.7, board);
                assert!((0.5..=21.5).contains(&x) && (0.5..=17.5).contains(&y), "Tier {i} bei {x},{y}");
                assert!((3.0..=16.0).contains(&z));
            }
        }
    }

    #[test]
    fn creatures_move_and_differ() {
        let board = (0.0, 0.0, 22.0, 18.0);
        assert_ne!(creature_pos(0, 0.0, board), creature_pos(0, 30.0, board));
        assert_ne!(creature_pos(0, 5.0, board), creature_pos(1, 5.0, board));
    }

    #[test]
    fn a_tiny_board_does_not_panic() {
        let _ = creature_pos(3, 12.0, (0.0, 0.0, 1.0, 1.0));
        let _ = mote_pos(3, 12.0, (0.0, 0.0, 1.0, 1.0));
    }

    #[test]
    fn dust_floats_low_over_the_board() {
        let board = (0.0, 0.0, 22.0, 18.0);
        for i in 0..MOTES {
            for step in 0..200 {
                let (x, y, z) = mote_pos(i, step as f32 * 2.3, board);
                assert!((0.5..=21.5).contains(&x) && (0.5..=17.5).contains(&y), "Staub {i} bei {x},{y}");
                assert!((2.0..=11.5).contains(&z), "Staub {i} in Höhe {z}");
            }
        }
        assert_ne!(mote_pos(0, 0.0, board), mote_pos(0, 40.0, board), "es treibt");
    }
}
