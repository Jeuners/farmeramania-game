//! Die Mühle als kleine Szene im Mühlen-Fenster: Steinturm mit Flügeln, Mahlwerk mit zwei Zahnrädern,
//! ein Sack, der sich mit dem laufenden Auftrag füllt, und fertige Säcke im Gras. Alles prozedural;
//! Flügel, Räder und Körner bewegen sich nur, solange ein Auftrag läuft.

use std::f32::consts::{FRAC_PI_2, TAU};

use macroquad::prelude::*;

use crate::modal::Rect;
use crate::ui::{self, color, rgba, Rgb};

const SKY: Rgb = (0.17, 0.22, 0.27);
const GRASS: Rgb = (0.27, 0.42, 0.22);
const STONE: Rgb = (0.74, 0.67, 0.57);
const STONE_DARK: Rgb = (0.52, 0.46, 0.39);
const ROOF: Rgb = (0.55, 0.27, 0.20);
const WOOD: Rgb = (0.62, 0.45, 0.28);
const WOOD_DARK: Rgb = (0.36, 0.25, 0.16);
const SAIL: Rgb = (0.93, 0.89, 0.80);
const SACK: Rgb = (0.84, 0.75, 0.57);
/// Leerer Sack, solange nichts läuft (deckend, damit sich die Rundungen nicht überlagern).
const SACK_IDLE: Rgb = (0.47, 0.43, 0.37);
const GRAIN: Rgb = (0.93, 0.80, 0.45);
/// Entwurfshöhe der Szene; alle Maße unten beziehen sich darauf.
const DESIGN_H: f32 = 200.0;
const GROUND: f32 = 0.82;
const SAIL_SPEED: f32 = 1.3;
/// Ruhestellung der Flügel (schräg statt als Kreuz).
const SAIL_REST: f32 = 0.4;
const GEAR_SPEED: f32 = 2.2;
const GEAR_TEETH: usize = 10;
const GRAINS: usize = 5;
const MAX_SACKS: u32 = 5;

/// Was die Szene zeigt.
pub struct SceneState {
    /// Läuft gerade ein Auftrag?
    pub busy: bool,
    /// Fortschritt des laufenden Auftrags 0..1 (füllt den Sack)
    pub frac: f32,
    /// Fertiges Futter im Lager (als Säcke im Gras, gedeckelt)
    pub sacks: u32,
    /// Laufzeit in Sekunden; bei reduzierter Bewegung 0
    pub time: f32,
}

pub fn draw(rect: Rect, s: &SceneState) {
    let (x, y, w, h) = rect;
    let k = h / DESIGN_H;
    let ground_y = y + h * GROUND;
    ui::rounded(x, y, w, h, 12.0, rgba(SKY, 1.0));
    ui::rounded(x, ground_y - 6.0 * k, w, y + h - ground_y + 6.0 * k, 12.0, rgba(GRASS, 1.0));
    let spin = if s.busy { s.time } else { 0.0 };
    let cx = x + w * 0.24;
    draw_tower(cx, ground_y, k, SAIL_REST + spin * SAIL_SPEED);
    let gear = (x + w * 0.56, y + h * 0.48);
    draw_gear(gear.0, gear.1, 26.0 * k, spin * GEAR_SPEED, WOOD);
    let small = (gear.0 + 42.0 * k, gear.1 + 14.0 * k);
    draw_gear(small.0, small.1, 16.0 * k, -spin * GEAR_SPEED * 26.0 / 16.0, WOOD_DARK);
    let sack = (x + w * 0.80, ground_y);
    draw_filling_sack(sack, k, s.frac.clamp(0.0, 1.0), s.busy);
    if s.busy {
        draw_grains((small.0, small.1 + 16.0 * k), (sack.0, ground_y - 50.0 * k), s.time);
    }
    for i in 0..s.sacks.min(MAX_SACKS) {
        draw_sack(cx + (48.0 + i as f32 * 20.0) * k, ground_y + 4.0 * k, 0.6 * k);
    }
}

fn quad(a: Vec2, b: Vec2, c: Vec2, d: Vec2, col: Color) {
    draw_triangle(a, b, c, col);
    draw_triangle(a, c, d, col);
}

/// Turm, Dach, Tür und vier Flügel um die Nabe.
fn draw_tower(cx: f32, base: f32, k: f32, angle: f32) {
    let (half_base, half_top, height) = (32.0 * k, 20.0 * k, 82.0 * k);
    let top = base - height;
    quad(vec2(cx - half_base, base), vec2(cx + half_base, base), vec2(cx + half_top, top), vec2(cx - half_top, top), rgba(STONE, 1.0));
    quad(vec2(cx + half_base * 0.35, base), vec2(cx + half_base, base), vec2(cx + half_top, top), vec2(cx + half_top * 0.35, top), rgba(STONE_DARK, 0.55));
    ui::rounded(cx - 8.0 * k, base - 26.0 * k, 16.0 * k, 26.0 * k, 6.0 * k, rgba(WOOD_DARK, 1.0));
    draw_circle(cx, top + 26.0 * k, 5.0 * k, rgba(WOOD_DARK, 1.0));
    draw_triangle(vec2(cx - 28.0 * k, top + 2.0 * k), vec2(cx + 28.0 * k, top + 2.0 * k), vec2(cx, top - 24.0 * k), rgba(ROOF, 1.0));
    let hub = vec2(cx, top - 4.0 * k);
    for i in 0..4 {
        draw_blade(hub, angle + i as f32 * FRAC_PI_2, k);
    }
    draw_circle(hub.x, hub.y, 6.0 * k, rgba(WOOD_DARK, 1.0));
}

fn draw_blade(hub: Vec2, angle: f32, k: f32) {
    let dir = vec2(angle.cos(), angle.sin());
    let side = vec2(-dir.y, dir.x);
    let (inner, outer, width) = (14.0 * k, 66.0 * k, 14.0 * k);
    let tip = hub + dir * outer;
    draw_line(hub.x, hub.y, tip.x, tip.y, 3.0 * k, rgba(WOOD_DARK, 1.0));
    let (a, b) = (hub + dir * inner, tip);
    quad(a, b, b + side * width, a + side * width, rgba(SAIL, 1.0));
    for t in [0.33, 0.66] {
        let p = a + (b - a) * t;
        let q = p + side * width;
        draw_line(p.x, p.y, q.x, q.y, 1.5 * k, rgba(WOOD, 0.9));
    }
}

fn draw_gear(cx: f32, cy: f32, r: f32, angle: f32, col: Rgb) {
    for i in 0..GEAR_TEETH {
        let a = angle + i as f32 * TAU / GEAR_TEETH as f32;
        let (c, s) = (a.cos(), a.sin());
        draw_line(cx + c * r * 0.7, cy + s * r * 0.7, cx + c * r * 1.25, cy + s * r * 1.25, r * 0.32, rgba(col, 1.0));
    }
    draw_circle(cx, cy, r, rgba(col, 1.0));
    draw_circle(cx, cy, r * 0.62, rgba(color::BG, 0.35));
    draw_line(cx - angle.cos() * r * 0.6, cy - angle.sin() * r * 0.6, cx + angle.cos() * r * 0.6, cy + angle.sin() * r * 0.6, r * 0.18, rgba(col, 1.0));
    draw_circle(cx, cy, r * 0.2, rgba(WOOD_DARK, 1.0));
}

fn draw_sack(cx: f32, base: f32, k: f32) {
    let (w, h) = (34.0 * k, 40.0 * k);
    ui::rounded(cx - w / 2.0, base - h, w, h, 10.0 * k, rgba(SACK, 1.0));
    draw_rectangle(cx - w * 0.3, base - h + 6.0 * k, w * 0.6, 3.0 * k, rgba(WOOD, 1.0));
}

/// Sack unter dem Mahlwerk; die Körnerfüllung zeigt den Fortschritt des laufenden Auftrags.
fn draw_filling_sack(at: (f32, f32), k: f32, frac: f32, busy: bool) {
    let (cx, base) = at;
    let (w, h) = (44.0 * k, 52.0 * k);
    ui::rounded(cx - w / 2.0, base - h, w, h, 12.0 * k, rgba(if busy { SACK } else { SACK_IDLE }, 1.0));
    let fill = (h - 8.0 * k) * frac;
    if fill > 0.0 {
        ui::rounded(cx - w / 2.0 + 4.0 * k, base - 4.0 * k - fill, w - 8.0 * k, fill, 8.0 * k, rgba(GRAIN, 1.0));
    }
}

/// Fallende Körner zwischen Mahlwerk und Sack.
fn draw_grains(from: (f32, f32), to: (f32, f32), time: f32) {
    for i in 0..GRAINS {
        let t = (time * 0.9 + i as f32 / GRAINS as f32).fract();
        let x = from.0 + (to.0 - from.0) * t;
        let y = from.1 + (to.1 - from.1) * t * t;
        draw_circle(x, y, 2.5, rgba(GRAIN, 1.0 - t * 0.4));
    }
}
