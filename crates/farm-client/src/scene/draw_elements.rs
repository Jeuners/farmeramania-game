//! Landschaftsbauteile im Stil einer Modelleisenbahn: Bäume, Häuser, Teich, Zaun, Zug.

use macroquad::prelude::*;

use super::draw::{polygon, proj, quad, rgb, shade};
use super::theme::{Palette, Rgb};
use super::{Element, Kind, Theme};
use crate::iso::Iso;

/// Ein Wagen des Zuges (Mitte, Richtung, Länge, Farbe).
#[derive(Debug, Clone, Copy)]
pub struct Car {
    pub x: f32,
    pub y: f32,
    pub yaw: f32,
    pub length: f32,
    pub color: Rgb,
    pub locomotive: bool,
    /// Kisten auf dem Wagen (höchstens drei), je eine Farbe pro bestellter Ware.
    pub cargo: [Option<Rgb>; MAX_CRATES],
}

pub const MAX_CRATES: usize = 3;

/// Kistenfarbe einer Ware: gleiche Kennung, gleiche Farbe; warme, gut unterscheidbare Töne.
pub fn crate_color(id: &str) -> Rgb {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    let hue = (hash % 360) as f32 / 360.0;
    let (s, v) = (0.55, 0.85);
    let h6 = hue * 6.0;
    let (i, f) = (h6.floor() as i32 % 6, h6.fract());
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// Quader mit beliebiger Drehung; `z0`/`h` in Pixeln (bei Zoom 1). Sichtbare Seiten werden hinten nach vorn gemalt.
#[allow(clippy::too_many_arguments)]
pub(super) fn yaw_box(iso: &Iso, cx: f32, cy: f32, yaw: f32, len: f32, wid: f32, z0: f32, h: f32, color: Rgb) {
    let (c, s) = (yaw.cos(), yaw.sin());
    let corner = |lx: f32, ly: f32| (cx + lx * c - ly * s, cy + lx * s + ly * c);
    let local = [(-len / 2.0, -wid / 2.0), (len / 2.0, -wid / 2.0), (len / 2.0, wid / 2.0), (-len / 2.0, wid / 2.0)];
    let pts: Vec<(f32, f32)> = local.iter().map(|&(lx, ly)| corner(lx, ly)).collect();
    // Sichtbar sind die Seiten, deren Mitte auf dem Bildschirm unter der Mitte des Körpers liegt (egal wie gedreht).
    let center = proj(iso, cx, cy, 0.0);
    let mut faces: Vec<(f32, [Vec2; 4], f32)> = Vec::new();
    for i in 0..4 {
        let (a, b) = (pts[i], pts[(i + 1) % 4]);
        let mid = proj(iso, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, 0.0);
        let facing = mid.y - center.y;
        if facing <= 0.0 {
            continue;
        }
        let light = if mid.x < center.x { 0.78 } else { 0.9 };
        faces.push((facing, [proj(iso, a.0, a.1, z0), proj(iso, b.0, b.1, z0), proj(iso, b.0, b.1, z0 + h), proj(iso, a.0, a.1, z0 + h)], light));
    }
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, q, light) in faces {
        quad(q[0], q[1], q[2], q[3], rgb(shade(color, light), 1.0));
    }
    let top: Vec<Vec2> = pts.iter().map(|p| proj(iso, p.0, p.1, z0 + h)).collect();
    quad(top[0], top[1], top[2], top[3], rgb(shade(color, 1.12), 1.0));
    // Kantenlicht: schmale helle Linien auf der Oberkante lassen Körper plastisch wirken
    if h >= 2.0 {
        for i in 0..4 {
            let (a, b) = (top[i], top[(i + 1) % 4]);
            draw_line(a.x, a.y, b.x, b.y, (0.9 * iso.zoom).max(0.6), Color::new(1.0, 1.0, 0.95, 0.16));
        }
    }
}

/// Wind: sanftes Schwanken (-1..1), je Ort leicht versetzt, mit kleinen Böen.
pub(super) fn wind(time: f32, x: f32, y: f32) -> f32 {
    (time * 1.3 + x * 0.9 + y * 0.6).sin() * 0.7 + (time * 2.9 + x * 2.1).sin() * 0.3
}

/// Ring am Boden (Wellen im Wasser).
fn ring_ground(iso: &Iso, gx: f32, gy: f32, r: f32, width: f32, color: Color, z: f32) {
    let pts: Vec<Vec2> = (0..=24)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 24.0;
            proj(iso, gx + a.cos() * r, gy + a.sin() * r, z)
        })
        .collect();
    for w in pts.windows(2) {
        draw_line(w[0].x, w[0].y, w[1].x, w[1].y, width, color);
    }
}

/// Satteldach über einem Quader gleicher Drehung.
#[allow(clippy::too_many_arguments)]
pub(super) fn gable_roof(iso: &Iso, cx: f32, cy: f32, yaw: f32, len: f32, wid: f32, base_z: f32, height: f32, color: Rgb) {
    let (c, s) = (yaw.cos(), yaw.sin());
    let at = |lx: f32, ly: f32, z: f32| {
        let (gx, gy) = (cx + lx * c - ly * s, cy + lx * s + ly * c);
        let p = proj(iso, gx, gy, z);
        (p, p.y)
    };
    let (ol, ow) = (len / 2.0 + 0.05, wid / 2.0 + 0.06);
    let p = |lx, ly, z| at(lx, ly, z).0;
    let ridge_a = p(-ol, 0.0, base_z + height);
    let ridge_b = p(ol, 0.0, base_z + height);
    // zwei Dachflächen: eine zum Betrachter hin, eine davon weg; die abgewandte zuerst
    let side_neg = [p(-ol, -ow, base_z), p(ol, -ow, base_z), ridge_b, ridge_a];
    let side_pos = [p(-ol, ow, base_z), p(ol, ow, base_z), ridge_b, ridge_a];
    let depth_neg = at(0.0, -ow, base_z).1;
    let depth_pos = at(0.0, ow, base_z).1;
    let (far, near, far_f, near_f) = if depth_neg < depth_pos { (side_neg, side_pos, 0.82, 1.0) } else { (side_pos, side_neg, 0.82, 1.0) };
    quad(far[0], far[1], far[2], far[3], rgb(shade(color, far_f), 1.0));
    quad(near[0], near[1], near[2], near[3], rgb(shade(color, near_f), 1.0));
    // Giebeldreiecke
    for end in [-ol, ol] {
        let (a, b, top) = (p(end, -ow, base_z), p(end, ow, base_z), p(end, 0.0, base_z + height));
        draw_triangle(a, b, top, rgb(shade(color, 0.7), 1.0));
    }
}

pub(super) fn ellipse_ground(iso: &Iso, gx: f32, gy: f32, r: f32, color: Color, z: f32) {
    let pts: Vec<Vec2> = (0..20)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 20.0;
            proj(iso, gx + a.cos() * r, gy + a.sin() * r, z)
        })
        .collect();
    polygon(&pts, color);
}

/// Schatten am Boden: wirft entlang der Lichtrichtung, länger bei tiefer Sonne, weich durch zwei Lagen.
pub(super) fn shadow(iso: &Iso, gx: f32, gy: f32, r: f32, alpha: f32) {
    let light = super::light::current();
    let (dx, dy) = light.shadow_dir;
    let len = r * light.shadow_stretch;
    let (cx, cy) = (gx + dx * len * 0.5, gy + dy * len * 0.5);
    let strength = alpha * light.shadow_strength;
    for (grow, weight) in [(1.22, 0.45), (1.0, 0.75)] {
        let (major, minor) = ((r + len * 0.5) * grow, r * 0.9 * grow);
        let pts: Vec<Vec2> = (0..22)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 22.0;
                let (u, v) = (a.cos() * major, a.sin() * minor);
                proj(iso, cx + u * dx - v * dy, cy + u * dy + v * dx, 0.0)
            })
            .collect();
        polygon(&pts, Color::new(0.02, 0.02, 0.06, strength * weight));
    }
}

fn foliage(pal: &Palette, e: &Element) -> Rgb {
    pal.foliage[e.variant as usize % 3]
}

pub fn draw_element(e: &Element, pal: &Palette, theme: Theme, iso: &Iso, time: f32) {
    let z = iso.zoom * e.scale;
    let yaw = e.yaw.to_radians();
    match e.kind {
        Kind::Oak | Kind::Birch => {
            let base = foliage(pal, e);
            let base = if e.kind == Kind::Birch { shade(base, 1.25) } else { base };
            shadow(iso, e.x, e.y, e.kind.radius() * e.scale * 0.9, 0.18);
            let trunk = if e.kind == Kind::Birch { (0.9, 0.88, 0.82) } else { (0.40, 0.27, 0.15) };
            yaw_box(iso, e.x, e.y, 0.0, 0.1, 0.1, 0.0, 12.0 * e.scale, trunk);
            let c = proj(iso, e.x, e.y, 20.0 * e.scale);
            let r = 15.0 * z;
            let w = wind(time, e.x, e.y) * z;
            draw_circle(c.x + 5.0 * z + 0.5 * w, c.y + 6.0 * z, r * 0.95, rgb(shade(base, 0.72), 1.0));
            draw_circle(c.x - 6.0 * z + 0.7 * w, c.y + 3.0 * z, r * 0.9, rgb(shade(base, 0.85), 1.0));
            draw_circle(c.x + w, c.y - 2.0 * z, r, rgb(base, 1.0));
            draw_circle(c.x - 4.0 * z + 1.4 * w, c.y - 6.0 * z, r * 0.55, rgb(shade(base, 1.22), 1.0));
        }
        Kind::Pine => {
            let base = foliage(pal, e);
            shadow(iso, e.x, e.y, 0.32 * e.scale, 0.18);
            yaw_box(iso, e.x, e.y, 0.0, 0.08, 0.08, 0.0, 8.0 * e.scale, (0.38, 0.26, 0.15));
            let snowy = theme == Theme::Winter;
            for (i, (w, h, lift)) in [(17.0, 17.0, 6.0), (13.0, 16.0, 16.0), (9.0, 15.0, 26.0)].iter().enumerate() {
                let c = proj(iso, e.x, e.y, lift * e.scale);
                let (hw, hh) = (w * z, h * z);
                let col = shade(base, 1.0 - 0.1 * i as f32);
                let tip = vec2(c.x + wind(time, e.x, e.y) * (0.5 + 0.5 * i as f32) * z, c.y - hh);
                draw_triangle(vec2(c.x - hw, c.y), vec2(c.x + hw, c.y), tip, rgb(col, 1.0));
                draw_triangle(vec2(c.x, c.y), vec2(c.x + hw, c.y), tip, rgb(shade(col, 0.82), 1.0));
                if snowy {
                    draw_triangle(vec2(c.x - hw * 0.55, c.y - hh * 0.55), vec2(c.x + hw * 0.55, c.y - hh * 0.55), vec2(c.x, c.y - hh), Color::new(0.96, 0.98, 1.0, 1.0));
                }
            }
        }
        Kind::Palm => {
            shadow(iso, e.x, e.y, 0.3 * e.scale, 0.16);
            let lean = if e.variant.is_multiple_of(2) { 5.0 } else { -5.0 };
            let (a, b) = (proj(iso, e.x, e.y, 0.0), proj(iso, e.x, e.y, 30.0 * e.scale));
            let top = vec2(b.x + lean * z, b.y);
            draw_line(a.x, a.y, top.x, top.y, 4.0 * z, rgb((0.55, 0.40, 0.24), 1.0));
            let sway = (time * 1.4 + e.x * 1.7 + e.y).sin() * 2.0 * z;
            let leaf = foliage(pal, e);
            for i in 0..7 {
                let ang = std::f32::consts::TAU * i as f32 / 7.0;
                let tip = vec2(top.x + ang.cos() * 17.0 * z + sway, top.y + ang.sin() * 7.0 * z + 7.0 * z);
                draw_line(top.x, top.y, tip.x, tip.y, 3.2 * z, rgb(leaf, 1.0));
                draw_line(top.x, top.y, tip.x, tip.y, 1.2 * z, rgb(shade(leaf, 1.3), 1.0));
            }
            draw_circle(top.x, top.y + 1.0 * z, 2.5 * z, rgb((0.45, 0.30, 0.15), 1.0));
        }
        Kind::Bush => {
            let base = shade(foliage(pal, e), 1.05);
            let c = proj(iso, e.x, e.y, 5.0 * e.scale);
            shadow(iso, e.x, e.y, 0.25 * e.scale, 0.15);
            let w = wind(time, e.x, e.y) * 0.5 * z;
            draw_circle(c.x - 5.0 * z, c.y + 1.0 * z, 6.5 * z, rgb(shade(base, 0.85), 1.0));
            draw_circle(c.x + 5.0 * z, c.y + 1.0 * z, 6.0 * z, rgb(shade(base, 0.8), 1.0));
            draw_circle(c.x + w, c.y - 2.0 * z, 7.5 * z, rgb(base, 1.0));
        }
        Kind::House | Kind::Barn => {
            yard(iso, e.x, e.y, e.kind.radius() * e.scale, yaw);
            draw_house(e, pal, iso, yaw, time);
        }
        Kind::Pond => {
            let r = e.kind.radius() * e.scale;
            ellipse_ground(iso, e.x, e.y, r + 0.16, rgb(pal.shore, 1.0), 0.2);
            ellipse_ground(iso, e.x, e.y, r, rgb(pal.water, 1.0), 0.4);
            ellipse_ground(iso, e.x - r * 0.25, e.y - r * 0.2, r * 0.55, rgb(shade(pal.water, 1.25), 0.65), 0.6);
            for k in 0..3 {
                let phase = (time * 0.22 + k as f32 / 3.0).fract();
                ring_ground(iso, e.x + r * 0.1, e.y, r * (0.2 + 0.75 * phase), (1.1 * iso.zoom).max(0.7), Color::new(1.0, 1.0, 1.0, 0.34 * (1.0 - phase)), 0.7);
            }
            for k in 0..5 {
                let a = time * (0.25 + 0.05 * k as f32) + k as f32 * 1.7;
                let (sx, sy) = (e.x + a.cos() * r * 0.62, e.y + a.sin() * r * 0.5);
                let tw = ((time * 3.1 + k as f32 * 2.3).sin() * 0.5 + 0.5).powi(3);
                let g = proj(iso, sx, sy, 0.8);
                draw_circle(g.x, g.y, 1.6 * iso.zoom, Color::new(1.0, 1.0, 0.95, 0.15 + 0.7 * tw));
            }
        }
        Kind::Rock => {
            let base = if theme == Theme::Winter { (0.72, 0.76, 0.82) } else { (0.52, 0.52, 0.5) };
            let c = proj(iso, e.x, e.y, 3.0 * e.scale);
            let pts = [vec2(-7.0, 3.0), vec2(-5.0, -4.0), vec2(2.0, -6.0), vec2(8.0, -1.0), vec2(6.0, 4.0)];
            let shape: Vec<Vec2> = pts.iter().map(|p| c + *p * z).collect();
            polygon(&shape, rgb(shade(base, 0.8), 1.0));
            draw_triangle(shape[1], shape[2], c + vec2(0.0, -1.0) * z, rgb(shade(base, 1.2), 1.0));
        }
        Kind::Haystack => {
            let c = proj(iso, e.x, e.y, 6.0 * e.scale);
            shadow(iso, e.x, e.y, 0.28, 0.15);
            draw_circle(c.x, c.y, 8.0 * z, rgb((0.85, 0.70, 0.30), 1.0));
            draw_circle(c.x - 2.0 * z, c.y - 2.0 * z, 5.0 * z, rgb((0.94, 0.80, 0.40), 1.0));
        }
        Kind::Fence => {
            let (c, s) = (yaw.cos(), yaw.sin());
            let wood = (0.62, 0.45, 0.27);
            for i in 0..4 {
                let l = -0.45 + 0.3 * i as f32;
                yaw_box(iso, e.x + l * c, e.y + l * s, yaw, 0.05, 0.05, 0.0, 9.0, wood);
            }
            yaw_box(iso, e.x, e.y, yaw, 1.0, 0.03, 4.0, 1.6, shade(wood, 1.1));
            yaw_box(iso, e.x, e.y, yaw, 1.0, 0.03, 7.0, 1.6, shade(wood, 1.1));
        }
        Kind::Lamp => {
            yaw_box(iso, e.x, e.y, 0.0, 0.05, 0.05, 0.0, 17.0, (0.2, 0.2, 0.22));
            let top = proj(iso, e.x, e.y, 19.0);
            let amount = super::light::glow_amount(super::light::current().night);
            if amount > 0.0 {
                // Lichtkegel am Boden und Hof um die Lampe, in der Lichtebene (bleibt warm, auch wenn die Szene blau wird)
                let foot = proj(iso, e.x, e.y, 0.05);
                let k = std::f32::consts::SQRT_2 * 0.5 * iso.zoom;
                super::light::push_glow(super::light::Glow { x: foot.x, y: foot.y, rx: 0.8 * iso.tile_w * k, ry: 0.8 * iso.tile_h * k, color: (1.0, 0.74, 0.36), strength: 0.5 * amount });
                super::light::push_glow(super::light::Glow { x: top.x, y: top.y, rx: 13.0 * iso.zoom, ry: 13.0 * iso.zoom, color: (1.0, 0.84, 0.5), strength: 0.7 * amount });
            }
            draw_circle(top.x, top.y, 5.5 * iso.zoom, Color::new(1.0, 0.9, 0.5, 0.18));
            draw_circle(top.x, top.y, 2.4 * iso.zoom, Color::new(1.0, 0.93, 0.6, 1.0));
        }
        Kind::Station => draw_station(e, iso, yaw),
        Kind::Bench => {
            let wood = (0.58, 0.40, 0.24);
            shadow(iso, e.x, e.y, 0.3, 0.14);
            yaw_box(iso, e.x, e.y, yaw, 0.5, 0.2, 4.5, 1.8, wood);
            yaw_box(iso, e.x - 0.07 * yaw.sin(), e.y + 0.07 * yaw.cos(), yaw, 0.5, 0.035, 6.5, 5.0, shade(wood, 0.9));
            for l in [-0.19_f32, 0.19] {
                yaw_box(iso, e.x + l * yaw.cos(), e.y + l * yaw.sin(), yaw, 0.04, 0.17, 0.0, 4.5, (0.28, 0.28, 0.3));
            }
        }
        Kind::Well => draw_well(e, iso, yaw),
        Kind::Scarecrow => draw_scarecrow(e, iso, yaw, time),
        Kind::Flowers => draw_flower_bed(e, theme, iso, time),
        Kind::Bin => draw_bin(e, iso),
    }
}

thread_local! {
    static EMPTY_BINS: std::cell::RefCell<Vec<(f32, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Welche Mülltonnen gerade leer sind (Gartenkoordinaten); alle anderen quellen etwas über.
pub fn set_empty_bins(spots: Vec<(f32, f32)>) {
    EMPTY_BINS.with(|b| *b.borrow_mut() = spots);
}

/// Grüne Mülltonne auf Rollen. Voll: Deckel steht offen, ein Sack und eine Flasche schauen heraus.
fn draw_bin(e: &Element, iso: &Iso) {
    let empty = EMPTY_BINS.with(|b| b.borrow().iter().any(|&(x, y)| (x - e.x).abs() < 0.01 && (y - e.y).abs() < 0.01));
    let green = (0.24, 0.44, 0.33);
    shadow(iso, e.x, e.y, 0.2, 0.2);
    yaw_box(iso, e.x, e.y, 0.0, 0.22, 0.24, 1.0, 11.0, green);
    yaw_box(iso, e.x, e.y, 0.0, 0.25, 0.27, 11.5, 1.2, shade(green, 0.8));
    if empty {
        yaw_box(iso, e.x, e.y, 0.0, 0.25, 0.27, 12.7, 1.0, shade(green, 1.15));
        return;
    }
    yaw_box(iso, e.x - 0.12, e.y - 0.12, 0.0, 0.05, 0.25, 12.5, 7.0, shade(green, 1.1));
    let z = iso.zoom;
    let sack = proj(iso, e.x, e.y, 13.5);
    draw_circle(sack.x, sack.y, 5.2 * z, rgb((0.20, 0.20, 0.23), 1.0));
    draw_circle(sack.x - 1.4 * z, sack.y - 1.6 * z, 2.2 * z, rgb((0.34, 0.34, 0.38), 1.0));
    let neck = proj(iso, e.x + 0.05, e.y - 0.02, 16.0);
    draw_line(neck.x, neck.y + 3.0 * z, neck.x + 1.6 * z, neck.y - 4.0 * z, 2.2 * z, rgb((0.36, 0.66, 0.42), 1.0));
}

/// Zufallszahl 0..1 aus Ort und Index; gleiche Pflanze, gleiches Aussehen.
fn spot(x: f32, y: f32, i: u32, salt: u32) -> f32 {
    ((x * 12.9898 + y * 78.233 + i as f32 * 3.71 + salt as f32 * 1.37).sin() * 43_758.545).fract().abs()
}

/// Gestampfte Erde um ein Gebäude: ein weicher brauner Fleck lässt das Haus im Boden stehen.
fn yard(iso: &Iso, x: f32, y: f32, r: f32, yaw: f32) {
    let (c, s) = (yaw.cos(), yaw.sin());
    let pts: Vec<Vec2> = (0..22)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 22.0;
            let (lx, ly) = (a.cos() * r * 1.5 * (0.86 + 0.2 * spot(x, y, i, 1)), a.sin() * r * 1.25 * (0.86 + 0.2 * spot(x, y, i, 2)));
            proj(iso, x + lx * c - ly * s, y + lx * s + ly * c, 0.02)
        })
        .collect();
    polygon(&pts, Color::new(0.44, 0.34, 0.20, 0.32));
}

fn draw_well(e: &Element, iso: &Iso, yaw: f32) {
    let r = e.kind.radius() * e.scale;
    let z = iso.zoom * e.scale;
    shadow(iso, e.x, e.y, r, 0.16);
    // Steinkranz mit Wasser darin
    ellipse_ground(iso, e.x, e.y, r, rgb((0.58, 0.56, 0.52), 1.0), 2.0);
    ellipse_ground(iso, e.x, e.y, r * 0.94, rgb((0.76, 0.74, 0.70), 1.0), 4.2);
    ellipse_ground(iso, e.x, e.y, r * 0.66, rgb((0.16, 0.26, 0.38), 1.0), 4.6);
    ellipse_ground(iso, e.x - r * 0.2, e.y - r * 0.14, r * 0.36, rgb((0.34, 0.50, 0.64), 0.9), 4.7);
    for i in 0..8 {
        let a = std::f32::consts::TAU * i as f32 / 8.0 + 0.2;
        let p = proj(iso, e.x + a.cos() * r * 0.84, e.y + a.sin() * r * 0.84, 4.4);
        let g = 0.52 + 0.22 * spot(e.x, e.y, i, 9);
        draw_circle(p.x, p.y, 1.9 * z, rgb((g, g, g * 0.96), 1.0));
    }
    // Pfosten, Dach, Eimer
    for side in [-1.0_f32, 1.0] {
        let (px, py) = (e.x - yaw.sin() * side * r * 0.8, e.y + yaw.cos() * side * r * 0.8);
        yaw_box(iso, px, py, yaw, 0.07, 0.07, r * 0.9, 13.0 * e.scale, (0.44, 0.31, 0.19));
    }
    gable_roof(iso, e.x, e.y, yaw, r * 2.0, r * 1.6, 13.0 * e.scale + r, 5.5 * e.scale, (0.52, 0.25, 0.20));
    let top = proj(iso, e.x, e.y, 13.0 * e.scale + r + 1.0);
    let low = proj(iso, e.x, e.y, r * 1.1);
    draw_line(top.x, top.y, low.x, low.y, 1.0 * iso.zoom, rgb((0.86, 0.83, 0.72), 0.9));
    quad(vec2(low.x - 3.4 * z, low.y), vec2(low.x + 3.4 * z, low.y), vec2(low.x + 2.4 * z, low.y + 4.6 * z), vec2(low.x - 2.4 * z, low.y + 4.6 * z), rgb((0.58, 0.40, 0.22), 1.0));
}

fn draw_scarecrow(e: &Element, iso: &Iso, yaw: f32, time: f32) {
    let z = iso.zoom * e.scale;
    let (c, s) = (yaw.cos(), yaw.sin());
    let straw = (0.88, 0.74, 0.34);
    let post = (0.45, 0.32, 0.18);
    let w = wind(time, e.x, e.y) * 0.6 * z; // er wackelt im Wind
    shadow(iso, e.x, e.y, 0.24 * e.scale, 0.16);
    yaw_box(iso, e.x, e.y, 0.0, 0.08, 0.08, 0.0, 17.0 * e.scale, post);
    yaw_box(iso, e.x, e.y, yaw, 0.86 * e.scale, 0.07, 12.5 * e.scale, 0.9, shade(post, 1.08));
    // Stroh an den Ärmen
    for side in [-1.0_f32, 1.0] {
        let p = proj(iso, e.x + c * side * 0.43 * e.scale, e.y + s * side * 0.43 * e.scale, 12.8 * e.scale);
        for k in [-0.6_f32, 0.0, 0.6] {
            let d = vec2(side, k).normalize() * (5.0 + 2.0 * spot(e.x, e.y, 3, side as u32)) * z;
            draw_line(p.x + w * 0.4, p.y, p.x + d.x + w, p.y + d.y, 1.3 * z, rgb(straw, 1.0));
        }
    }
    // Rock, Kopf, Hut, Gesicht
    let (top, bot) = (proj(iso, e.x, e.y, 13.0 * e.scale), proj(iso, e.x, e.y, 3.5 * e.scale));
    quad(vec2(top.x - 5.6 * z + w * 0.3, top.y), vec2(top.x + 5.6 * z + w * 0.3, top.y), vec2(bot.x + 9.0 * z + w, bot.y), vec2(bot.x - 9.0 * z + w, bot.y), rgb((0.60, 0.29, 0.24), 1.0));
    let head = proj(iso, e.x, e.y, 17.0 * e.scale);
    let (hx, hy) = (head.x + w, head.y);
    draw_circle(hx, hy, 4.6 * z, rgb(straw, 1.0));
    draw_circle(hx - 1.3 * z, hy - 1.3 * z, 2.5 * z, rgb(shade(straw, 1.18), 1.0));
    for k in [-2.4_f32, -0.9, 0.9, 2.4] {
        draw_line(hx + k * z * 0.6, hy - 3.6 * z, hx + k * z, hy - 5.6 * z, 1.1 * z, rgb(shade(straw, 1.1), 1.0));
    }
    draw_circle(hx, hy - 4.6 * z, 6.6 * z, rgb((0.30, 0.22, 0.15), 1.0));
    draw_circle(hx, hy - 5.6 * z, 3.6 * z, rgb((0.40, 0.30, 0.19), 1.0));
    for (ex, ey) in [(-1.5_f32, -0.7_f32), (1.5, -0.7)] {
        draw_circle(hx + ex * z, hy + ey * z, 0.8 * z, rgb((0.14, 0.10, 0.06), 1.0));
    }
    draw_line(hx - 1.2 * z, hy + 1.6 * z, hx + 1.2 * z, hy + 1.6 * z, 0.8 * z, rgb((0.14, 0.10, 0.06), 0.8));
}

fn flower_color(theme: Theme, i: usize) -> Rgb {
    let picks: [Rgb; 4] = match theme {
        Theme::Winter => [(0.92, 0.94, 1.0), (0.80, 0.88, 0.98), (0.96, 0.90, 0.86), (0.74, 0.82, 0.94)],
        Theme::Tropical => [(0.98, 0.35, 0.42), (0.99, 0.78, 0.25), (0.95, 0.45, 0.75), (0.90, 0.30, 0.30)],
        Theme::Forest => [(0.85, 0.80, 0.95), (0.95, 0.92, 0.60), (0.60, 0.70, 0.95), (0.90, 0.60, 0.80)],
        _ => [(0.98, 0.85, 0.30), (0.98, 0.98, 0.94), (0.90, 0.45, 0.70), (0.55, 0.65, 0.95)],
    };
    picks[i % picks.len()]
}

/// Blumenbeet: dunkle Erde mit einem Ring aus Blüten, die im Wind schwanken.
fn draw_flower_bed(e: &Element, theme: Theme, iso: &Iso, time: f32) {
    let r = e.kind.radius() * e.scale;
    let z = iso.zoom * e.scale;
    let soil = if theme == Theme::Winter { (0.55, 0.56, 0.60) } else { (0.36, 0.25, 0.15) };
    ellipse_ground(iso, e.x, e.y, r * 1.12, rgb((0.28, 0.20, 0.12), 1.0), 0.02);
    ellipse_ground(iso, e.x, e.y, r * 0.92, rgb(soil, 1.0), 0.06);
    for i in 0..10 {
        let a = std::f32::consts::TAU * (i as f32 / 10.0 + 0.13 * spot(e.x, e.y, i as u32, 5));
        let rad = r * (0.18 + 0.66 * spot(e.x, e.y, i as u32, 6));
        let (fx, fy) = (e.x + a.cos() * rad, e.y + a.sin() * rad * 0.7);
        let sway = wind(time, fx, fy) * 1.3 * z;
        let base = proj(iso, fx, fy, 0.2);
        let bloom = proj(iso, fx, fy, (3.0 + 2.5 * spot(e.x, e.y, i as u32, 7)) * e.scale);
        draw_line(base.x, base.y, bloom.x + sway, bloom.y, 1.1 * z, rgb((0.24, 0.44, 0.19), 1.0));
        let c = flower_color(theme, i);
        draw_circle(bloom.x + sway, bloom.y, 2.4 * z, rgb(c, 1.0));
        draw_circle(bloom.x + sway - 0.7 * z, bloom.y - 0.8 * z, 1.0 * z, rgb(shade(c, 1.25), 1.0));
        if spot(e.x, e.y, i as u32, 8) > 0.6 {
            draw_circle(bloom.x + sway, bloom.y, 0.8 * z, rgb((0.99, 0.92, 0.45), 1.0));
        }
    }
}

fn draw_house(e: &Element, pal: &Palette, iso: &Iso, yaw: f32, time: f32) {
    let barn = e.kind == Kind::Barn;
    let (len, wid, wall_h) = if barn { (1.25 * e.scale, 0.85 * e.scale, 20.0) } else { (0.95 * e.scale, 0.68 * e.scale, 16.0) };
    let walls = [(0.94, 0.89, 0.78), (0.83, 0.64, 0.50), (0.88, 0.82, 0.56)];
    let roofs = [(0.62, 0.24, 0.18), (0.34, 0.30, 0.32), (0.22, 0.36, 0.52)];
    let (wall, roof) = if barn { ((0.72, 0.18, 0.14), (0.28, 0.22, 0.22)) } else { (walls[e.variant as usize % 3], roofs[e.variant as usize % 3]) };
    shadow(iso, e.x, e.y, len * 0.62, 0.16);
    yaw_box(iso, e.x, e.y, yaw, len, wid, 0.0, wall_h, wall);
    // Tür und Fenster als kleine helle bzw. dunkle Kästchen an der Vorderseite
    let (c, s) = (yaw.cos(), yaw.sin());
    let front = |lx: f32, ly: f32| (e.x + lx * c - ly * s, e.y + lx * s + ly * c);
    // Die Wand, die zum Betrachter zeigt (auf dem Bildschirm weiter unten), trägt Tür und Fenster.
    let screen_y = |ly: f32| {
        let (gx, gy) = front(0.0, ly);
        proj(iso, gx, gy, 0.0).y
    };
    let side = if screen_y(wid / 2.0) >= screen_y(-wid / 2.0) { wid / 2.0 } else { -wid / 2.0 };
    let (dx, dy) = front(0.0, side + 0.01 * side.signum());
    yaw_box(iso, dx, dy, yaw, 0.16, 0.02, 0.0, 9.0, (0.35, 0.22, 0.14));
    let night = super::light::current().night;
    let glass = (0.55 + 0.45 * night, 0.75 + 0.07 * night, 0.9 - 0.45 * night);
    for lx in [-0.28 * len, 0.28 * len] {
        let (wx, wy) = front(lx, side + 0.01 * side.signum());
        yaw_box(iso, wx, wy, yaw, 0.13, 0.02, 8.0, 5.0, glass);
        let amount = super::light::glow_amount(night);
        if amount > 0.0 {
            let c = proj(iso, wx, wy, 10.5);
            super::light::push_glow(super::light::Glow { x: c.x, y: c.y, rx: 11.0 * iso.zoom, ry: 9.0 * iso.zoom, color: (1.0, 0.78, 0.4), strength: 0.7 * amount });
        }
    }
    gable_roof(iso, e.x, e.y, yaw, len, wid, wall_h, if barn { 11.0 } else { 10.0 }, roof);
    if !barn {
        let (hx, hy) = front(len * 0.25, -wid * 0.2);
        yaw_box(iso, hx, hy, yaw, 0.1, 0.1, wall_h + 6.0, 8.0, (0.55, 0.35, 0.3));
        // Rauch aus dem Schornstein (steigt, wächst, verweht mit dem Wind)
        let top = proj(iso, hx, hy, wall_h + 15.0);
        let seed = e.x * 1.7 + e.y * 0.9;
        for i in 0..5 {
            let age = (time * 0.35 + seed + i as f32 * 0.2).fract();
            let drift = (time * 0.5 + seed).sin() * 3.0;
            let (px, py) = (top.x + (age * 9.0 + drift * age) * iso.zoom, top.y - age * 26.0 * iso.zoom);
            draw_circle(px, py, (2.0 + 5.0 * age) * iso.zoom, Color::new(0.88, 0.88, 0.9, 0.38 * (1.0 - age)));
        }
    }
    let _ = pal;
}

fn draw_station(e: &Element, iso: &Iso, yaw: f32) {
    let (len, wid) = (1.6 * e.scale, 0.55 * e.scale);
    shadow(iso, e.x, e.y, 0.9, 0.1);
    yaw_box(iso, e.x, e.y, yaw, len, wid + 0.35, 0.0, 3.0, (0.78, 0.74, 0.66));
    yaw_box(iso, e.x, e.y, yaw, len * 0.62, wid * 0.8, 3.0, 15.0, (0.93, 0.87, 0.74));
    gable_roof(iso, e.x, e.y, yaw, len * 0.62, wid * 0.8, 18.0, 9.0, (0.60, 0.22, 0.18));
    let c = proj(iso, e.x, e.y, 12.0);
    draw_circle(c.x, c.y - 12.0 * iso.zoom, 3.2 * iso.zoom, Color::new(0.98, 0.96, 0.9, 1.0));
}

pub fn draw_car(car: &Car, iso: &Iso, time: f32) {
    // Schatten
    let sh = proj(iso, car.x + 0.08, car.y + 0.08, 0.0);
    draw_circle(sh.x, sh.y, 9.0 * iso.zoom, Color::new(0.0, 0.0, 0.0, 0.14));
    yaw_box(iso, car.x, car.y, car.yaw, car.length, 0.3, 1.5, 3.0, (0.12, 0.12, 0.14));
    if car.locomotive {
        yaw_box(iso, car.x, car.y, car.yaw, car.length, 0.32, 4.0, 9.0, car.color);
        let (c, s) = (car.yaw.cos(), car.yaw.sin());
        let (cx, cy) = (car.x - 0.3 * c, car.y - 0.3 * s);
        yaw_box(iso, cx, cy, car.yaw, 0.3, 0.34, 4.0, 15.0, (0.70, 0.18, 0.14));
        let (hx, hy) = (car.x + 0.3 * c, car.y + 0.3 * s);
        yaw_box(iso, hx, hy, car.yaw, 0.1, 0.1, 13.0, 6.0, (0.1, 0.1, 0.12));
        // Rauch
        let top = proj(iso, hx, hy, 21.0);
        for i in 0..4 {
            let age = (time * 0.9 + i as f32 * 0.25).fract();
            let (px, py) = (top.x + age * 8.0 * iso.zoom, top.y - age * 22.0 * iso.zoom);
            draw_circle(px, py, (3.0 + 5.0 * age) * iso.zoom, Color::new(0.9, 0.9, 0.92, 0.45 * (1.0 - age)));
        }
    } else if car.cargo.iter().all(Option::is_none) {
        yaw_box(iso, car.x, car.y, car.yaw, car.length, 0.32, 4.0, 10.0, car.color);
        yaw_box(iso, car.x, car.y, car.yaw, car.length * 1.02, 0.34, 13.5, 1.5, shade(car.color, 0.7));
    } else {
        draw_flatbed(car, iso);
    }
}

/// Offener Wagen mit Kisten: niedrige Ladefläche, darauf je Ware eine Kiste mit Deckel.
fn draw_flatbed(car: &Car, iso: &Iso) {
    yaw_box(iso, car.x, car.y, car.yaw, car.length, 0.32, 4.0, 4.0, car.color);
    yaw_box(iso, car.x, car.y, car.yaw, car.length * 1.02, 0.34, 7.5, 1.0, shade(car.color, 0.7));
    let (c, s) = (car.yaw.cos(), car.yaw.sin());
    let crates: Vec<Rgb> = car.cargo.iter().flatten().copied().collect();
    let step = car.length / (MAX_CRATES as f32 + 0.2);
    let first = -step * (crates.len() as f32 - 1.0) / 2.0;
    for (i, color) in crates.iter().enumerate() {
        let along = first + step * i as f32;
        let (cx, cy) = (car.x + along * c, car.y + along * s);
        yaw_box(iso, cx, cy, car.yaw, step * 0.82, 0.26, 8.5, 6.5, *color);
        yaw_box(iso, cx, cy, car.yaw, step * 0.86, 0.28, 15.0, 1.0, shade(*color, 1.2));
    }
}

#[cfg(test)]
mod crate_tests {
    use super::*;

    #[test]
    fn a_ware_always_gets_the_same_valid_color() {
        for id in ["cress", "salad", "wheat", "acorn", ""] {
            let c = crate_color(id);
            assert_eq!(c, crate_color(id));
            assert!([c.0, c.1, c.2].iter().all(|v| (0.0..=1.0).contains(v)), "{id}: {c:?}");
        }
    }

    #[test]
    fn different_wares_mostly_look_different() {
        let ids = ["cress", "salad", "wheat", "carrot", "hay", "oats", "maize", "rhubarb"];
        let colors: std::collections::HashSet<[u32; 3]> = ids.iter().map(|id| {
            let c = crate_color(id);
            [(c.0 * 20.0) as u32, (c.1 * 20.0) as u32, (c.2 * 20.0) as u32]
        }).collect();
        assert!(colors.len() >= 6, "nur {} verschiedene Farben bei {} Waren", colors.len(), ids.len());
    }

    #[test]
    fn spots_are_fixed_and_between_zero_and_one() {
        for i in 0..64 {
            let v = spot(3.25, 7.5, i, 5);
            assert_eq!(v, spot(3.25, 7.5, i, 5), "gleicher Ort, gleicher Wert");
            assert!((0.0..1.0).contains(&v), "{v}");
        }
        let values: std::collections::HashSet<u32> = (0..64).map(|i| (spot(3.25, 7.5, i, 5) * 20.0) as u32).collect();
        assert!(values.len() >= 10, "die Blumen stehen zu gleichmäßig: {}", values.len());
    }

    #[test]
    fn flower_colors_are_valid_in_every_garden() {
        for theme in [Theme::Meadow, Theme::Village, Theme::Forest, Theme::Tropical, Theme::Winter] {
            for i in 0..10 {
                let c = flower_color(theme, i);
                assert!([c.0, c.1, c.2].iter().all(|v| (0.0..=1.0).contains(v)), "{theme:?} {i}: {c:?}");
            }
        }
    }
}
