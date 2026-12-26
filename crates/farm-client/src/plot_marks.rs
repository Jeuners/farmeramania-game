//! Statusmarken auf den Feldern und Ställen: „fertig“ (Leuchten, Funkeln, Häkchen), Hunger, Mist, Dünger, Wasser.
//! Alles Bildschirm-Geometrie um die Kachelmitte (cx, cy); `z` ist der Zoom, `hw`/`hh` die halbe Kachelgröße.

use macroquad::prelude::*;

const SPARKLES: usize = 3;

/// Lage und Größe einer Kachel auf dem Bildschirm.
#[derive(Debug, Clone, Copy)]
pub struct Tile {
    pub cx: f32,
    pub cy: f32,
    pub hw: f32,
    pub hh: f32,
    pub z: f32,
}

/// Ein Funkeln: Versatz zur Kachelmitte in Kachelbreiten/-höhen und Helligkeit 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Twinkle {
    pub dx: f32,
    pub dy: f32,
    pub alpha: f32,
    pub size: f32,
}

fn hash01(seed: u32, salt: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Funkeln zur Zeit `t`: jedes Sternchen steigt auf, wird heller und verblasst; je Kachel (seed) versetzt.
pub fn twinkles(seed: u32, t: f32) -> [Twinkle; SPARKLES] {
    std::array::from_fn(|i| {
        let salt = i as u32 * 7 + 1;
        let cycle = 1.8 + 0.8 * hash01(seed, salt);
        let phase = (t / cycle + hash01(seed, salt + 1)).fract();
        let alpha = (std::f32::consts::PI * phase).sin().max(0.0);
        Twinkle {
            dx: (hash01(seed, salt + 2) - 0.5) * 0.9,
            dy: -0.1 - 0.7 * phase + (hash01(seed, salt + 3) - 0.5) * 0.2,
            alpha,
            size: 0.55 + 0.45 * hash01(seed, salt + 4),
        }
    })
}

/// Vierzackiger Stern.
fn star(cx: f32, cy: f32, r: f32, color: Color) {
    let n = r * 0.28;
    draw_triangle(vec2(cx, cy - r), vec2(cx + n, cy), vec2(cx - n, cy), color);
    draw_triangle(vec2(cx, cy + r), vec2(cx + n, cy), vec2(cx - n, cy), color);
    draw_triangle(vec2(cx - r, cy), vec2(cx, cy + n), vec2(cx, cy - n), color);
    draw_triangle(vec2(cx + r, cy), vec2(cx, cy + n), vec2(cx, cy - n), color);
}

/// Weiches goldenes Leuchten auf dem Boden (unter dem Modell zeichnen).
pub fn draw_ready_glow(cx: f32, cy: f32, hw: f32, hh: f32, time: f32) {
    let pulse = 0.75 + 0.25 * (time * 2.2).sin();
    for (grow, alpha) in [(1.0, 0.16), (0.76, 0.20), (0.5, 0.24)] {
        draw_ellipse(cx, cy, hw * grow, hh * grow, 0.0, Color::new(1.0, 0.82, 0.25, alpha * pulse));
    }
}

/// Funkelnde Sterne über dem Objekt und, bei großen Objekten, ein schwebendes Häkchen (über dem Modell zeichnen).
pub fn draw_ready_marks(tile: Tile, time: f32, seed: u32, badge: bool) {
    let Tile { cx, cy, hw, hh, z } = tile;
    for t in twinkles(seed, time) {
        let r = 5.2 * z * t.size;
        star(cx + t.dx * hw * 2.0, cy + t.dy * hh * 2.0, r, Color::new(1.0, 0.96, 0.7, 0.85 * t.alpha));
    }
    if badge {
        let bob = (time * 2.6 + seed as f32).sin() * 2.0 * z;
        let (bx, by) = (cx, cy - hh * 1.55 + bob);
        let r = 7.5 * z;
        draw_circle(bx + 0.8 * z, by + 1.2 * z, r, Color::new(0.0, 0.0, 0.0, 0.25));
        draw_circle(bx, by, r, Color::new(0.96, 0.74, 0.18, 1.0));
        draw_circle_lines(bx, by, r, 1.4 * z, Color::new(1.0, 0.93, 0.6, 1.0));
        let w = 1.9 * z;
        draw_line(bx - 3.4 * z, by + 0.2 * z, bx - 1.0 * z, by + 2.8 * z, w, WHITE);
        draw_line(bx - 1.0 * z, by + 2.8 * z, bx + 3.6 * z, by - 2.8 * z, w, WHITE);
    }
}

/// Hungrig: rote Sprechblase mit Ausrufezeichen, die leicht schwebt.
pub fn draw_hungry(cx: f32, cy: f32, hh: f32, z: f32, time: f32) {
    let bob = (time * 3.0).sin() * 1.6 * z;
    let (bx, by) = (cx, cy - hh * 1.6 + bob);
    let r = 8.5 * z;
    draw_circle(bx + 0.8 * z, by + 1.2 * z, r, Color::new(0.0, 0.0, 0.0, 0.25));
    draw_triangle(vec2(bx - 3.0 * z, by + r * 0.8), vec2(bx + 3.0 * z, by + r * 0.8), vec2(bx, by + r * 1.45), Color::new(0.82, 0.18, 0.12, 1.0));
    draw_circle(bx, by, r, Color::new(0.82, 0.18, 0.12, 1.0));
    draw_circle_lines(bx, by, r, 1.4 * z, Color::new(1.0, 0.8, 0.75, 1.0));
    draw_rectangle(bx - 1.2 * z, by - 4.8 * z, 2.4 * z, 5.6 * z, WHITE);
    draw_circle(bx, by + 4.6 * z, 1.5 * z, WHITE);
}

/// Wassertropfen (gegossen).
pub fn draw_droplet(x: f32, y: f32, z: f32) {
    let c = Color::new(0.32, 0.64, 1.0, 1.0);
    draw_triangle(vec2(x, y - 6.5 * z), vec2(x - 3.6 * z, y), vec2(x + 3.6 * z, y), c);
    draw_circle(x, y, 3.6 * z, c);
    draw_circle(x - 1.2 * z, y - 0.8 * z, 1.1 * z, Color::new(0.85, 0.94, 1.0, 0.9));
}

/// Keimling (gedüngt).
pub fn draw_sprout(x: f32, y: f32, z: f32) {
    let leaf = Color::new(0.42, 0.85, 0.3, 1.0);
    draw_line(x, y + 3.0 * z, x, y - 1.0 * z, 1.5 * z, Color::new(0.3, 0.6, 0.2, 1.0));
    draw_triangle(vec2(x, y - 1.0 * z), vec2(x - 5.5 * z, y - 3.0 * z), vec2(x - 1.0 * z, y - 5.0 * z), leaf);
    draw_triangle(vec2(x, y - 1.0 * z), vec2(x + 5.5 * z, y - 3.0 * z), vec2(x + 1.0 * z, y - 5.0 * z), leaf);
}

/// Misthaufen (Stall muss ausgemistet werden).
pub fn draw_mound(x: f32, y: f32, z: f32) {
    let brown = Color::new(0.45, 0.29, 0.14, 1.0);
    draw_circle(x - 3.0 * z, y + 1.0 * z, 3.4 * z, Color::new(0.38, 0.24, 0.11, 1.0));
    draw_circle(x + 3.0 * z, y + 1.0 * z, 3.2 * z, Color::new(0.38, 0.24, 0.11, 1.0));
    draw_circle(x, y - 1.2 * z, 3.8 * z, brown);
    draw_circle(x - 1.0 * z, y - 2.4 * z, 1.2 * z, Color::new(0.62, 0.45, 0.26, 0.9));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twinkles_stay_close_to_the_tile_and_fade_smoothly() {
        for seed in [0, 1, 77, 4096] {
            for step in 0..300 {
                for t in twinkles(seed, step as f32 * 0.07) {
                    assert!((0.0..=1.0).contains(&t.alpha), "alpha {}", t.alpha);
                    assert!(t.dx.abs() <= 0.5 && (-1.0..=0.0).contains(&t.dy), "{t:?}");
                    assert!((0.5..=1.0).contains(&t.size));
                }
            }
        }
    }

    #[test]
    fn twinkles_move_over_time_and_differ_between_tiles() {
        assert_ne!(twinkles(3, 0.0), twinkles(3, 1.0));
        assert_ne!(twinkles(3, 0.5), twinkles(4, 0.5));
        assert_eq!(twinkles(3, 0.5), twinkles(3, 0.5), "deterministisch");
    }

    #[test]
    fn at_any_moment_something_sparkles() {
        let lit = (0..200).filter(|i| twinkles(9, *i as f32 * 0.05).iter().any(|t| t.alpha > 0.3)).count();
        assert!(lit > 150, "nur {lit}/200 Zeitpunkte mit sichtbarem Funkeln");
    }
}
