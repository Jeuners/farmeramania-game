//! Eigene Modelle im Modellbahn-Stil für Pflanzen, Bäume, Tiere und Deko. Alles wird aus Formen
//! gezeichnet (wie die Szenerie) und dreht deshalb mit der Platte. Aussehen: siehe `classify`.

use farm_core::{ItemKind, PlotStatus};
use macroquad::prelude::*;

use super::classify::{self, AnimalStyle, Decor, Plan, PlantClass, TreeClass};
use super::draw::{proj, quad, rgb, shade};
use super::draw_elements::{draw_element, gable_roof, shadow, wind, yaw_box};
use super::theme::{Rgb, Theme};
use super::variety::{self, Look};
use super::{Element, Kind};
use crate::iso::Iso;

/// Was gezeichnet werden soll: ein Objekt im Garten (Mitte in Gartenkoordinaten, Größe in Kacheln).
pub struct Model<'a> {
    pub id: &'a str,
    pub kind: &'a ItemKind,
    pub x: f32,
    pub y: f32,
    pub w: u8,
    pub h: u8,
    pub status: PlotStatus,
    /// Gezüchtete Sorte (nur Pflanzen): andere Farben, Muster, Größe und Schau-Merkmale.
    pub genome: Option<farm_core::Genome>,
}

impl Model<'_> {
    /// Wachstum 0..1 (hungrige Ställe zählen als ausgewachsen)
    fn progress(&self) -> f32 {
        match self.status {
            PlotStatus::Growing { percent } => percent as f32 / 100.0,
            PlotStatus::Ready | PlotStatus::Hungry => 1.0,
        }
    }

    fn ripe(&self) -> bool {
        self.status == PlotStatus::Ready
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn dot(iso: &Iso, gx: f32, gy: f32, z: f32, radius: f32, color: Rgb, alpha: f32) {
    let p = proj(iso, gx, gy, z);
    draw_circle(p.x, p.y, radius * iso.zoom, rgb(color, alpha));
}

/// Kugelartige Form mit Licht von links oben und Schatten unten rechts (Schaumstoff-Optik).
fn blob(iso: &Iso, gx: f32, gy: f32, z: f32, radius: f32, color: Rgb) {
    let p = proj(iso, gx, gy, z);
    let r = radius * iso.zoom;
    draw_circle(p.x + r * 0.16, p.y + r * 0.2, r, rgb(shade(color, 0.7), 1.0));
    draw_circle(p.x, p.y, r * 0.96, rgb(color, 1.0));
    draw_circle(p.x - r * 0.28, p.y - r * 0.3, r * 0.5, rgb(shade(color, 1.22), 1.0));
}

pub fn draw_model(m: &Model, iso: &Iso, time: f32) {
    match m.kind {
        ItemKind::Field => draw_field(iso, m.x, m.y, true),
        ItemKind::Plant => draw_plant(m, iso, time),
        ItemKind::Tree => draw_tree(m, iso, time),
        ItemKind::Animal => draw_pen(m, iso, time),
        ItemKind::Vanity => draw_decor(m, iso, time),
        _ => draw_gift(m.x, m.y, classify::accent_color(m.id), iso),
    }
}

// ---------- Pflanzen ----------

fn draw_plant(m: &Model, iso: &Iso, time: f32) {
    let class = classify::plant_class(m.id);
    let look = m.genome.as_ref().map(Look::of);
    let (leaf, ripe_color) = (classify::leaf_color(m.id), look.map_or(classify::ripe_color(m.id), |l| l.accent));
    let progress = m.progress();
    let growth = 0.18 + 0.82 * progress;
    let (x, y) = (m.x, m.y);
    draw_field(iso, x, y, false);
    // Pflanzen in Reihen
    let grid = if class == PlantClass::Grain { 4 } else { 3 };
    let step = 0.62 / (grid - 1) as f32;
    for j in 0..grid {
        for i in 0..grid {
            let (gx, gy) = (x - 0.31 + i as f32 * step, y - 0.31 + j as f32 * step);
            let sway = (time * 1.6 + gx * 2.3 + gy * 1.7).sin();
            draw_tuft(iso, class, m.id, gx, gy, growth, m.ripe(), (leaf, ripe_color), sway, look.as_ref());
        }
    }
    if let Some(g) = &m.genome {
        variety::draw_effects(g, iso, x, y, time, m.ripe());
    }
}

/// Acker: gepflügte Erde mit Furchen. Ein leerer Acker ist frisch umgegraben (dunkler, mit Erdkrumen und Rand).
fn draw_field(iso: &Iso, x: f32, y: f32, empty: bool) {
    let half = 0.46;
    let soil = if empty { (0.33, 0.21, 0.12) } else { (0.37, 0.25, 0.15) };
    if empty {
        // niedriger Rand aus Grasnarbe, damit der leere Acker als Fläche erkennbar ist
        let rim = half + 0.03;
        quad(proj(iso, x - rim, y - rim, 0.0), proj(iso, x + rim, y - rim, 0.0), proj(iso, x + rim, y + rim, 0.0), proj(iso, x - rim, y + rim, 0.0), rgb((0.30, 0.38, 0.16), 1.0));
    }
    quad(proj(iso, x - half, y - half, 0.0), proj(iso, x + half, y - half, 0.0), proj(iso, x + half, y + half, 0.0), proj(iso, x - half, y + half, 0.0), rgb(soil, 1.0));
    for i in 0..4 {
        let off = -0.33 + i as f32 * 0.22;
        let (a, b) = (proj(iso, x - half + 0.03, y + off, 0.2), proj(iso, x + half - 0.03, y + off, 0.2));
        draw_line(a.x, a.y, b.x, b.y, 2.2 * iso.zoom, rgb(shade(soil, 0.72), 1.0));
        draw_line(a.x, a.y - 1.0, b.x, b.y - 1.0, 1.0 * iso.zoom, rgb(shade(soil, 1.25), 0.8));
    }
    if empty {
        // Erdkrumen, fest verteilt (kein Zufall, damit nichts flackert)
        for k in 0..7 {
            let (u, v) = ((k as f32 * 0.37).fract() - 0.5, (k as f32 * 0.61 + 0.2).fract() - 0.5);
            let p = proj(iso, x + u * 0.8, y + v * 0.8, 0.4);
            draw_circle(p.x, p.y, 1.3 * iso.zoom, rgb(shade(soil, 1.35), 0.9));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tuft(iso: &Iso, class: PlantClass, id: &str, gx: f32, gy: f32, growth: f32, ripe: bool, colors: (Rgb, Rgb), sway: f32, look: Option<&Look>) {
    let (leaf, accent) = colors;
    let p = proj(iso, gx, gy, 0.5);
    let s = iso.zoom * look.map_or(1.0, |l| l.scale);
    let seed = gx * 3.1 + gy * 1.7;
    match class {
        PlantClass::Grain => {
            let tall = if classify::base_name(id).contains("maize") || classify::base_name(id).contains("corn") { 1.5 } else { 1.0 };
            let h = (5.0 + 12.0 * growth) * tall;
            let col = mix(leaf, accent, if ripe { 1.0 } else { growth * growth * 0.6 });
            for (i, k) in [-1.5_f32, 0.0, 1.5].into_iter().enumerate() {
                let top = vec2(p.x + (k + sway * 0.6) * s, p.y - h * s);
                draw_line(p.x + k * s, p.y, top.x, top.y, 1.4 * s, rgb(shade(col, 0.9), 1.0));
                if growth > 0.7 {
                    // Muster bei Ähren: jede zweite Ähre in der Zweitfarbe
                    let head = match look {
                        Some(l) if l.pattern != farm_core::Pattern::Plain && i == 1 => l.accent2,
                        _ => mix(col, accent, 0.7),
                    };
                    draw_circle(top.x, top.y, 1.5 * s, rgb(head, 1.0));
                }
            }
            if tall > 1.0 && growth > 0.6 {
                draw_circle(p.x + 2.0 * s, p.y - h * 0.55 * s, 2.2 * s, rgb(accent, 1.0));
            }
        }
        PlantClass::Leafy => {
            let r = (1.8 + 3.6 * growth) * s;
            draw_circle(p.x - r * 0.7, p.y - r * 0.4, r, rgb(shade(leaf, 0.85), 1.0));
            draw_circle(p.x + r * 0.7, p.y - r * 0.4, r, rgb(shade(leaf, 0.95), 1.0));
            draw_circle(p.x, p.y - r * 1.1, r * 1.05, rgb(leaf, 1.0));
            if ripe {
                draw_circle(p.x - r * 0.2, p.y - r * 1.3, r * 0.5, rgb(shade(leaf, 1.3), 1.0));
            }
        }
        PlantClass::Root => {
            let h = (3.0 + 7.0 * growth) * s;
            for k in [-1.4_f32, 1.4] {
                draw_triangle(vec2(p.x + k * s - 1.2 * s, p.y), vec2(p.x + k * s + 1.2 * s, p.y), vec2(p.x + (k * 1.5 + sway * 0.4) * s, p.y - h), rgb(leaf, 1.0));
            }
            draw_triangle(vec2(p.x - 1.4 * s, p.y), vec2(p.x + 1.4 * s, p.y), vec2(p.x, p.y - h * 1.15), rgb(shade(leaf, 1.1), 1.0));
            if ripe {
                variety::paint(p.x, p.y + 0.5 * s, 2.3 * s, accent, look, seed);
            }
        }
        PlantClass::Flower => {
            let h = (3.0 + 8.0 * growth) * s;
            draw_line(p.x, p.y, p.x + sway * 0.5 * s, p.y - h, 1.2 * s, rgb(shade(leaf, 0.9), 1.0));
            let top = vec2(p.x + sway * 0.5 * s, p.y - h);
            if growth > 0.55 {
                let r = (1.6 + 2.6 * growth) * s;
                let big = classify::base_name(id).contains("sunflower");
                let r = if big { r * 1.4 } else { r };
                variety::paint(top.x, top.y, r, accent, look, seed);
                draw_circle(top.x, top.y, r * 0.42, rgb(if big { (0.3, 0.2, 0.1) } else { shade(accent, 0.7) }, 1.0));
            } else {
                draw_circle(top.x, top.y, 1.4 * s, rgb(leaf, 1.0));
            }
        }
        PlantClass::Fruiting => {
            let r = (2.2 + 3.4 * growth) * s;
            draw_circle(p.x, p.y - r * 0.8, r, rgb(shade(leaf, 0.92), 1.0));
            draw_circle(p.x - r * 0.4, p.y - r * 1.1, r * 0.7, rgb(shade(leaf, 1.15), 1.0));
            if ripe || growth > 0.75 {
                let fruit = if ripe { accent } else { mix(leaf, accent, 0.3) };
                for (dx, dy) in [(-0.7, -0.4), (0.8, -0.8), (0.1, -1.5)] {
                    let (fx, fy, fr) = (p.x + dx * r, p.y + dy * r, (1.2 + 0.6 * growth) * s);
                    if ripe {
                        variety::paint(fx, fy, fr, fruit, look, seed + dx);
                    } else {
                        draw_circle(fx, fy, fr, rgb(fruit, 1.0));
                    }
                }
            }
        }
        PlantClass::Generic => {
            let h = (3.0 + 7.0 * growth) * s;
            for k in [-1.6_f32, 0.0, 1.6] {
                draw_line(p.x + k * s, p.y, p.x + (k * 1.4 + sway * 0.4) * s, p.y - h * (1.0 - 0.15 * k.abs()), 1.6 * s, rgb(shade(leaf, 1.0 - 0.08 * k.abs()), 1.0));
            }
            if ripe {
                variety::paint(p.x, p.y - h, 1.8 * s, accent, look, seed);
            }
        }
    }
}

// ---------- Bäume ----------

fn draw_tree(m: &Model, iso: &Iso, time: f32) {
    let (x, y) = (m.x, m.y);
    let scale = 0.92 + (classify::hash(m.id) % 17) as f32 / 100.0;
    let progress = m.progress();
    let (crown, fruit) = (classify::crown_color(m.id), classify::ripe_color(m.id));
    shadow(iso, x, y, 0.42 * scale, 0.2);
    match classify::tree_class(m.id) {
        TreeClass::Broadleaf => {
            yaw_box(iso, x, y, 0.0, 0.13, 0.13, 0.0, 15.0 * scale, (0.42, 0.28, 0.16));
            let base = 22.0 * scale;
            let spots = [(-0.2, 0.05, 0.0, 13.0), (0.2, 0.0, 1.0, 12.5), (0.0, -0.18, 6.0, 12.0), (0.02, 0.18, 2.0, 12.0), (0.0, 0.0, 9.0, 14.0)];
            let w = wind(time, x, y) * 0.018;
            for (dx, dy, dz, r) in spots {
                blob(iso, x + dx * scale + w * (0.4 + dz * 0.1), y + dy * scale, base + dz, r * scale, shade(crown, 0.9 + dz * 0.012));
            }
            // Blüte, grüne Früchte, reife Früchte
            let places = [(-0.28, 0.1, 6.0), (0.25, 0.05, 8.0), (0.05, -0.22, 15.0), (-0.1, 0.22, 9.0), (0.22, 0.2, 5.0), (-0.22, -0.1, 14.0), (0.1, 0.0, 19.0), (0.0, 0.3, 4.0)];
            for (i, (dx, dy, dz)) in places.iter().enumerate() {
                let (gx, gy, z) = (x + dx * scale, y + dy * scale, base + dz);
                if m.ripe() {
                    dot(iso, gx, gy, z, 2.8, fruit, 1.0);
                } else if progress > 0.6 {
                    dot(iso, gx, gy, z, 1.2 + 1.6 * (progress - 0.6) / 0.4, mix(crown, fruit, 0.25), 1.0);
                } else if progress > 0.3 && i % 2 == 0 {
                    dot(iso, gx, gy, z, 1.7, (0.98, 0.9, 0.93), 1.0);
                }
            }
        }
        TreeClass::Conifer => {
            yaw_box(iso, x, y, 0.0, 0.1, 0.1, 0.0, 9.0 * scale, (0.4, 0.27, 0.16));
            for (i, (w, h, lift)) in [(17.0, 17.0, 6.0), (13.5, 16.0, 17.0), (9.5, 15.0, 28.0)].iter().enumerate() {
                let c = proj(iso, x, y, lift * scale);
                let (hw, hh) = (w * scale * iso.zoom, h * scale * iso.zoom);
                let col = shade(crown, 1.0 - 0.1 * i as f32);
                draw_triangle(vec2(c.x - hw, c.y), vec2(c.x + hw, c.y), vec2(c.x, c.y - hh), rgb(col, 1.0));
                draw_triangle(vec2(c.x, c.y), vec2(c.x + hw, c.y), vec2(c.x, c.y - hh), rgb(shade(col, 0.8), 1.0));
            }
            if m.ripe() {
                for (dx, dy, dz) in [(-0.15, 0.1, 14.0), (0.18, 0.05, 24.0), (0.0, 0.2, 8.0)] {
                    dot(iso, x + dx, y + dy, dz * scale, 2.2, (0.5, 0.33, 0.2), 1.0);
                }
            }
        }
        TreeClass::Palm => {
            let (a, b) = (proj(iso, x, y, 0.0), proj(iso, x, y, 30.0 * scale));
            let top = vec2(b.x + 4.0 * iso.zoom, b.y);
            draw_line(a.x, a.y, top.x, top.y, 4.2 * iso.zoom, rgb((0.56, 0.4, 0.24), 1.0));
            let sway = (time * 1.4 + x * 1.7 + y).sin() * 2.0 * iso.zoom;
            for i in 0..7 {
                let ang = std::f32::consts::TAU * i as f32 / 7.0;
                let tip = vec2(top.x + ang.cos() * 18.0 * iso.zoom + sway, top.y + ang.sin() * 7.0 * iso.zoom + 8.0 * iso.zoom);
                draw_line(top.x, top.y, tip.x, tip.y, 3.4 * iso.zoom, rgb(shade(crown, 1.1), 1.0));
                draw_line(top.x, top.y, tip.x, tip.y, 1.2 * iso.zoom, rgb(shade(crown, 1.4), 1.0));
            }
            let fruit_color = if m.ripe() { fruit } else { mix(crown, fruit, 0.2 * progress) };
            for k in [-1.0_f32, 1.0, 0.0] {
                draw_circle(top.x + k * 2.6 * iso.zoom, top.y + 3.0 * iso.zoom, (1.8 + progress) * iso.zoom, rgb(fruit_color, 1.0));
            }
        }
    }
}

// ---------- Tiere ----------

/// Nur das Tier (ohne Gehege), Mitte bei Kachel (0,5; 0,5): für Symbole in Fenstern.
pub fn draw_animal_icon(id: &str, iso: &Iso, time: f32) {
    let mut style = classify::animal_style(id);
    style.size = 1.3 + 0.5 * style.size;
    draw_animal(iso, 0.5, 0.5, 0.55, &style, time, false, true);
}

enum PenPart {
    Fence { x: f32, y: f32, yaw: f32, len: f32 },
    Animal,
}

fn draw_pen(m: &Model, iso: &Iso, time: f32) {
    let mut style = classify::animal_style(m.id);
    let (w, h) = (m.w.max(1) as f32, m.h.max(1) as f32);
    let fit = pen_fit(&style, w, h);
    style.size = fit.size;
    let (x0, y0, x1, y1) = (m.x - w / 2.0 + 0.04, m.y - h / 2.0 + 0.04, m.x + w / 2.0 - 0.04, m.y + h / 2.0 - 0.04);
    // Boden: Stroh/Erde
    quad(proj(iso, x0, y0, 0.0), proj(iso, x1, y0, 0.0), proj(iso, x1, y1, 0.0), proj(iso, x0, y1, 0.0), rgb((0.78, 0.68, 0.44), 1.0));
    quad(proj(iso, x0 + 0.12, y0 + 0.12, 0.1), proj(iso, x1 - 0.12, y0 + 0.12, 0.1), proj(iso, x1 - 0.12, y1 - 0.12, 0.1), proj(iso, x0 + 0.12, y1 - 0.12, 0.1), rgb((0.7, 0.58, 0.36), 0.55));

    let mut parts: Vec<(f32, PenPart)> = Vec::new();
    let seg = 0.5;
    let push_edge = |parts: &mut Vec<(f32, PenPart)>, ax: f32, ay: f32, bx: f32, by: f32, yaw: f32| {
        let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
        let n = (len / seg).ceil().max(1.0) as usize;
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let (cx, cy) = (ax + (bx - ax) * t, ay + (by - ay) * t);
            parts.push((iso.depth(cx, cy), PenPart::Fence { x: cx, y: cy, yaw, len: len / n as f32 }));
        }
    };
    push_edge(&mut parts, x0, y0, x1, y0, 0.0);
    push_edge(&mut parts, x1, y0, x1, y1, std::f32::consts::FRAC_PI_2);
    push_edge(&mut parts, x1, y1, x0, y1, 0.0);
    push_edge(&mut parts, x0, y1, x0, y0, std::f32::consts::FRAC_PI_2);

    // Tier läuft ruhig im Gehege umher (hungrige Tiere stehen am Trog)
    let phase = (classify::hash(m.id) % 628) as f32 / 100.0;
    let (rx, ry) = (fit.walk_x, fit.walk_y);
    let t = time * 0.32 + phase;
    let moving = m.status != PlotStatus::Hungry;
    let (ax, ay, yaw) = if moving {
        let (dx, dy) = (-t.sin() * rx, (2.0 * t).cos() * ry * 2.0 * 0.9);
        (m.x + t.cos() * rx, m.y + (2.0 * t).sin() * ry * 0.9, dy.atan2(dx))
    } else {
        (m.x - (w * 0.18).min(fit.walk_x), m.y + (h * 0.1).min(fit.walk_y), 0.6)
    };
    parts.push((iso.depth(ax, ay), PenPart::Animal));
    // Futtertrog mit Heu in der hinteren Ecke
    let (tx, ty) = (x1 - 0.45, y0 + 0.45);
    parts.push((iso.depth(tx, ty), PenPart::Fence { x: tx, y: ty, yaw: f32::NAN, len: 0.0 }));

    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, part) in parts {
        match part {
            PenPart::Fence { yaw, .. } if yaw.is_nan() => {
                yaw_box(iso, tx, ty, 0.3, 0.5, 0.2, 0.0, 4.0, (0.55, 0.38, 0.22));
                dot(iso, tx, ty, 5.0, 4.0, (0.9, 0.78, 0.35), 1.0);
            }
            PenPart::Fence { x, y, yaw, len } => {
                let wood = (0.62, 0.45, 0.27);
                yaw_box(iso, x, y, yaw, 0.07, 0.07, 0.0, 9.0, wood);
                yaw_box(iso, x, y, yaw, len + 0.05, 0.035, 3.5, 1.5, shade(wood, 1.12));
                yaw_box(iso, x, y, yaw, len + 0.05, 0.035, 6.5, 1.5, shade(wood, 1.12));
            }
            PenPart::Animal => draw_animal(iso, ax, ay, yaw, &style, time, moving, m.ripe()),
        }
    }
}

/// Länge des Tiers (Schwanz bis Schnauze) in Kacheln bei `size = 1`, je Körperplan (aus `draw_animal`).
fn plan_length(plan: Plan) -> f32 {
    match plan {
        Plan::Quadruped => 0.75,
        Plan::Bird => 0.45,
        Plan::Rabbit => 0.36,
    }
}

/// Größe und Laufweg eines Tiers im Gehege.
#[derive(Debug, Clone, Copy)]
struct PenFit {
    size: f32,
    /// halbe Ausdehnung der Laufbahn um die Gehegemitte (Kacheln)
    walk_x: f32,
    walk_y: f32,
}

/// Abstand der Zäune vom Gehegerand plus etwas Luft (Kacheln).
const PEN_FENCE: f32 = 0.16;
/// Das größte Tier nimmt höchstens diesen Anteil der kürzeren Gehegeseite ein …
const PEN_MAX_SHARE: f32 = 0.62;
/// … und auch kleine Tiere bleiben mindestens so lang (damit man Hühner noch sieht).
const PEN_MIN_SHARE: f32 = 0.26;

/// Tiere passen ins Gehege: Arten behalten ihr Größenverhältnis (Pferd > Schaf > Huhn), wachsen mit
/// größeren Gehegen etwas mit und laufen nur so weit, dass sie nicht durch den Zaun ragen.
fn pen_fit(style: &AnimalStyle, w: f32, h: f32) -> PenFit {
    let side = w.min(h);
    let len = plan_length(style.plan);
    let grow = 0.57 * (1.0 + 0.5 * (side - 1.0));
    let size = (style.size * grow).clamp(PEN_MIN_SHARE * side / len, PEN_MAX_SHARE * side / len);
    let half = 0.5 * len * size;
    let walk = |span: f32| (0.5 * span - PEN_FENCE - half).max(0.03);
    PenFit { size, walk_x: walk(w), walk_y: walk(h) }
}

#[allow(clippy::too_many_arguments)]
fn draw_animal(iso: &Iso, x: f32, y: f32, yaw: f32, st: &AnimalStyle, time: f32, moving: bool, happy: bool) {
    let sz = st.size;
    let bob = if moving { (time * 7.0 + x * 3.0).sin().abs() * 1.2 } else { 0.0 } + if happy { (time * 5.0).sin().abs() * 1.0 } else { 0.0 };
    shadow(iso, x, y, 0.2 * sz, 0.2);
    let (c, s) = (yaw.cos(), yaw.sin());
    let at = |lx: f32, ly: f32| (x + lx * c - ly * s, y + lx * s + ly * c);
    match st.plan {
        Plan::Bird => {
            for ly in [-0.04, 0.04] {
                let (lx, lyy) = at(0.0, ly * sz);
                yaw_box(iso, lx, lyy, yaw, 0.025, 0.025, 0.0, 3.5 * sz, st.accent);
            }
            yaw_box(iso, x, y, yaw, 0.26 * sz, 0.17 * sz, 3.0 + bob, 7.0 * sz, st.body);
            let (tx, ty) = at(-0.16 * sz, 0.0);
            yaw_box(iso, tx, ty, yaw, 0.08 * sz, 0.07 * sz, 7.0 + bob, 5.0 * sz, shade(st.body, 0.88));
            let (hx, hy) = at(0.15 * sz, 0.0);
            yaw_box(iso, hx, hy, yaw, 0.11 * sz, 0.1 * sz, 8.5 + bob, 6.0 * sz, st.body);
            let (bx, by) = at(0.22 * sz, 0.0);
            yaw_box(iso, bx, by, yaw, 0.06 * sz, 0.05 * sz, 10.0 + bob, 2.2 * sz, st.accent_beak());
            if st.comb {
                yaw_box(iso, hx, hy, yaw, 0.05 * sz, 0.03 * sz, 14.5 + bob, 2.4 * sz, st.accent);
            }
        }
        Plan::Quadruped => {
            for (lx, ly) in [(-0.17, -0.08), (-0.17, 0.08), (0.17, -0.08), (0.17, 0.08)] {
                let (gx, gy) = at(lx * sz, ly * sz);
                yaw_box(iso, gx, gy, yaw, 0.05 * sz, 0.05 * sz, 0.0, 6.0 * sz, shade(st.accent, 1.2));
            }
            if st.wool {
                for (dx, dy, dz) in [(-0.14, 0.0, 9.0), (0.0, 0.07, 10.0), (0.0, -0.07, 10.0), (0.14, 0.0, 9.0), (0.0, 0.0, 12.0)] {
                    let (gx, gy) = at(dx * sz, dy * sz);
                    blob(iso, gx, gy, (dz + bob) * sz, 5.2 * sz, st.body);
                }
            } else {
                yaw_box(iso, x, y, yaw, 0.5 * sz, 0.24 * sz, 6.0 + bob, 8.5 * sz, st.body);
                if st.spots {
                    for (dx, dy) in [(-0.1, 0.03), (0.08, -0.05), (0.15, 0.06)] {
                        let (gx, gy) = at(dx * sz, dy * sz);
                        let p = proj(iso, gx, gy, (14.6 + bob) * sz);
                        draw_circle(p.x, p.y, 2.6 * sz * iso.zoom, rgb(st.accent, 0.95));
                    }
                }
            }
            let (hx, hy) = at(0.3 * sz, 0.0);
            yaw_box(iso, hx, hy, yaw, 0.2 * sz, 0.17 * sz, (8.0 + bob) * sz, 7.5 * sz, if st.wool { st.accent } else { shade(st.body, 1.04) });
            let (sx2, sy2) = at(0.41 * sz, 0.0);
            yaw_box(iso, sx2, sy2, yaw, 0.07 * sz, 0.12 * sz, (8.0 + bob) * sz, 3.5 * sz, if st.wool { shade(st.accent, 1.3) } else { st.accent_snout() });
            for ly in [-0.06, 0.06] {
                let (ex, ey) = at(0.26 * sz, ly * sz * 1.8);
                yaw_box(iso, ex, ey, yaw, 0.04, 0.04, (15.0 + bob) * sz, 3.0 * sz, shade(st.body, 0.85));
                if st.horns {
                    yaw_box(iso, ex, ey, yaw, 0.03, 0.03, (16.5 + bob) * sz, 3.4 * sz, (0.95, 0.93, 0.85));
                }
            }
            let (tx, ty) = at(-0.27 * sz, 0.0);
            yaw_box(iso, tx, ty, yaw, 0.05, 0.05, (10.0 + bob) * sz, 4.0 * sz, shade(st.body, 0.8));
        }
        Plan::Rabbit => {
            yaw_box(iso, x, y, yaw, 0.26 * sz, 0.18 * sz, 1.5 + bob, 7.0 * sz, st.body);
            let (hx, hy) = at(0.15 * sz, 0.0);
            yaw_box(iso, hx, hy, yaw, 0.12 * sz, 0.11 * sz, 5.0 + bob, 6.0 * sz, st.body);
            for ly in [-0.03, 0.03] {
                let (ex, ey) = at(0.14 * sz, ly * sz * 2.0);
                yaw_box(iso, ex, ey, yaw, 0.035, 0.035, 10.5 + bob, 8.0 * sz, st.body);
                yaw_box(iso, ex, ey, yaw, 0.02, 0.02, 11.5 + bob, 6.0 * sz, st.accent);
            }
            let (tx, ty) = at(-0.15 * sz, 0.0);
            dot(iso, tx, ty, 5.0 + bob, 2.4 * sz, (1.0, 1.0, 1.0), 1.0);
        }
    }
}

impl AnimalStyle {
    fn accent_beak(&self) -> Rgb {
        if self.comb || self.accent.0 > 0.7 { (0.95, 0.65, 0.2) } else { self.accent }
    }

    /// Schnauze: helles Rosa, bei dunklen Tieren etwas abgedunkelt.
    fn accent_snout(&self) -> Rgb {
        mix((0.93, 0.7, 0.7), self.accent, 0.35)
    }
}

// ---------- Deko und Sonstiges ----------

fn draw_decor(m: &Model, iso: &Iso, time: f32) {
    let (x, y) = (m.x, m.y);
    let size = m.w.max(m.h).max(1) as f32;
    let palette = Theme::Meadow.palette();
    let element = |kind: Kind, scale: f32| Element { kind, x, y, yaw: 0.0, variant: (classify::hash(m.id) % 3) as u8, scale };
    match classify::decor_kind(m.id) {
        Decor::Pine => draw_element(&element(Kind::Pine, 1.2), &palette, Theme::Meadow, iso, time),
        Decor::Tree => draw_element(&element(Kind::Oak, 1.1), &palette, Theme::Meadow, iso, time),
        Decor::House => draw_element(&element(if size > 1.0 { Kind::Barn } else { Kind::House }, size.max(1.0) * 0.9), &palette, Theme::Meadow, iso, time),
        Decor::Pond => draw_element(&element(Kind::Pond, size * 0.55), &palette, Theme::Meadow, iso, time),
        Decor::Rock => draw_element(&element(Kind::Rock, 1.5), &palette, Theme::Meadow, iso, time),
        Decor::Lamp => draw_element(&element(Kind::Lamp, 1.0), &palette, Theme::Meadow, iso, time),
        Decor::Haystack => draw_element(&element(Kind::Haystack, 1.2), &palette, Theme::Meadow, iso, time),
        Decor::Bench => {
            let wood = classify::accent_color(m.id);
            yaw_box(iso, x, y, 0.0, 0.5, 0.2, 4.0, 2.0, wood);
            yaw_box(iso, x, y - 0.08, 0.0, 0.5, 0.04, 6.0, 5.0, shade(wood, 0.9));
            for dx in [-0.2, 0.2] {
                yaw_box(iso, x + dx, y, 0.0, 0.04, 0.16, 0.0, 4.0, (0.3, 0.3, 0.32));
            }
        }
        Decor::Barrel => {
            let wood = (0.6, 0.4, 0.22);
            shadow(iso, x, y, 0.25, 0.18);
            yaw_box(iso, x, y, 0.4, 0.3, 0.3, 0.0, 11.0, wood);
            yaw_box(iso, x, y, 0.4, 0.32, 0.32, 3.0, 1.2, classify::accent_color(m.id));
            yaw_box(iso, x, y, 0.4, 0.32, 0.32, 8.0, 1.2, classify::accent_color(m.id));
        }
        Decor::FlowerBed => {
            let soil = (0.4, 0.27, 0.16);
            quad(proj(iso, x - 0.4, y - 0.3, 0.0), proj(iso, x + 0.4, y - 0.3, 0.0), proj(iso, x + 0.4, y + 0.3, 0.0), proj(iso, x - 0.4, y + 0.3, 0.0), rgb(soil, 1.0));
            for i in 0..6 {
                let (gx, gy) = (x - 0.3 + (i % 3) as f32 * 0.3, y - 0.12 + (i / 3) as f32 * 0.26);
                dot(iso, gx, gy, 4.0, 2.6, if i % 2 == 0 { classify::accent_color(m.id) } else { (1.0, 0.9, 0.4) }, 1.0);
            }
        }
        Decor::Well => draw_element(&element(Kind::Well, 1.0), &palette, Theme::Meadow, iso, time),
        Decor::Scarecrow => draw_element(&element(Kind::Scarecrow, 1.15), &palette, Theme::Meadow, iso, time),
        Decor::Fence => {
            let wood = (0.66, 0.46, 0.27);
            for dx in [-0.42_f32, -0.14, 0.14, 0.42] {
                yaw_box(iso, x + dx, y, 0.0, 0.08, 0.06, 0.0, 12.0, shade(wood, 1.05));
            }
            for z in [3.5, 8.0] {
                yaw_box(iso, x, y + 0.04, 0.0, 0.98, 0.03, z, 1.8, wood);
            }
        }
        Decor::Birdhouse => {
            let wood = (0.62, 0.43, 0.26);
            shadow(iso, x, y, 0.16, 0.18);
            yaw_box(iso, x, y, 0.0, 0.07, 0.07, 0.0, 17.0, shade(wood, 0.8));
            yaw_box(iso, x, y, 0.0, 0.26, 0.24, 17.0, 8.0, wood);
            dot(iso, x, y + 0.13, 21.5, 1.5, (0.16, 0.11, 0.08), 1.0);
            gable_roof(iso, x, y, 0.0, 0.34, 0.36, 25.0, 5.5, (0.70, 0.27, 0.22));
        }
        Decor::Statue => {
            let stone = (0.74, 0.74, 0.72);
            shadow(iso, x, y, 0.3, 0.2);
            yaw_box(iso, x, y, 0.0, 0.46, 0.46, 0.0, 4.0, shade(stone, 0.86));
            yaw_box(iso, x, y, 0.0, 0.32, 0.32, 4.0, 5.0, shade(stone, 0.94));
            yaw_box(iso, x, y, 0.0, 0.15, 0.20, 9.0, 11.0, stone);
            yaw_box(iso, x, y + 0.13, 0.0, 0.06, 0.06, 12.0, 8.0, shade(stone, 0.95));
            yaw_box(iso, x, y - 0.13, 0.0, 0.06, 0.06, 16.0, 10.0, shade(stone, 0.95));
            blob(iso, x, y, 23.0, 3.2, stone);
        }
        Decor::FlowerPot => {
            shadow(iso, x, y, 0.2, 0.18);
            yaw_box(iso, x, y, 0.0, 0.26, 0.26, 0.0, 7.0, (0.78, 0.42, 0.27));
            yaw_box(iso, x, y, 0.0, 0.31, 0.31, 7.0, 1.8, (0.86, 0.49, 0.32));
            for (dx, dy, z, color) in [(-0.07, 0.0, 13.0, (0.92, 0.33, 0.40)), (0.08, -0.04, 15.0, (0.98, 0.80, 0.30)), (0.02, 0.09, 12.0, (0.72, 0.45, 0.86))] {
                let (foot, head) = (proj(iso, x, y, 8.5), proj(iso, x + dx, y + dy, z));
                draw_line(foot.x, foot.y, head.x, head.y, 1.4 * iso.zoom, rgb((0.26, 0.55, 0.28), 1.0));
                dot(iso, x + dx, y + dy, z, 2.8, color, 1.0);
                dot(iso, x + dx, y + dy, z, 1.0, (1.0, 0.95, 0.70), 1.0);
            }
        }
        Decor::Windmill => draw_windmill(iso, x, y, size, time),
        Decor::Greenhouse => {
            let (glass, frame) = ((0.70, 0.88, 0.90), (0.90, 0.94, 0.93));
            let w = size * 0.8;
            shadow(iso, x, y, w * 0.55, 0.18);
            yaw_box(iso, x, y, 0.0, w, w * 0.72, 0.0, 3.0, (0.62, 0.56, 0.50));
            yaw_box(iso, x, y, 0.0, w * 0.97, w * 0.69, 3.0, 15.0, glass);
            for i in 0..4 {
                let d = (i as f32 / 3.0 - 0.5) * w * 0.94;
                yaw_box(iso, x + d, y + w * 0.35, 0.0, 0.05, 0.03, 3.0, 15.0, frame);
            }
            for i in 0..5 {
                dot(iso, x - w * 0.36 + i as f32 * w * 0.18, y + w * 0.35, 7.0 + (i % 2) as f32 * 2.0, 2.8, (0.32, 0.62, 0.34), 0.75);
            }
            gable_roof(iso, x, y, 0.0, w * 1.02, w * 0.78, 18.0, 11.0, shade(glass, 1.08));
        }
        Decor::Gazebo => {
            let white = (0.95, 0.93, 0.88);
            let w = size * 0.72;
            shadow(iso, x, y, w * 0.55, 0.18);
            yaw_box(iso, x, y, 0.0, w, w, 0.0, 3.0, (0.78, 0.70, 0.58));
            for (dx, dy) in [(-0.42, -0.42), (0.42, -0.42), (-0.42, 0.42), (0.42, 0.42)] {
                yaw_box(iso, x + dx * w, y + dy * w, 0.0, 0.09, 0.09, 3.0, 22.0, white);
            }
            // Zeltdach: vier Flächen von hinten nach vorn
            let corners: Vec<Vec2> = [(-0.58, -0.58), (0.58, -0.58), (0.58, 0.58), (-0.58, 0.58)].iter().map(|(dx, dy)| proj(iso, x + dx * w, y + dy * w, 25.0)).collect();
            let top = proj(iso, x, y, 42.0);
            let mut sides: Vec<usize> = (0..4).collect();
            sides.sort_by(|a, b| (corners[*a].y + corners[(*a + 1) % 4].y).total_cmp(&(corners[*b].y + corners[(*b + 1) % 4].y)));
            for i in sides {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                let light = if a.x + b.x < 2.0 * top.x { 1.0 } else { 0.82 };
                draw_triangle(a, b, top, rgb(shade((0.30, 0.52, 0.46), light), 1.0));
            }
            draw_circle(top.x, top.y, 2.2 * iso.zoom, rgb((0.92, 0.76, 0.34), 1.0));
        }
        Decor::Gift => draw_gift(x, y, classify::accent_color(m.id), iso),
        Decor::Pedestal => {
            let stone = (0.72, 0.7, 0.66);
            shadow(iso, x, y, 0.3, 0.18);
            yaw_box(iso, x, y, 0.0, 0.5, 0.5, 0.0, 5.0, stone);
            yaw_box(iso, x, y, 0.0, 0.3, 0.3, 5.0, 8.0, shade(stone, 1.08));
            blob(iso, x, y, 19.0, 5.0, classify::accent_color(m.id));
        }
    }
}

/// Holländermühle: gemauerter Turm, Haube und vier Flügel, die sich langsam drehen.
fn draw_windmill(iso: &Iso, x: f32, y: f32, size: f32, time: f32) {
    let wall = (0.90, 0.86, 0.76);
    let s = size * 0.5;
    shadow(iso, x, y, 0.55 * s, 0.2);
    for (i, w) in [0.86_f32, 0.76, 0.66, 0.58].iter().enumerate() {
        yaw_box(iso, x, y, 0.0, w * s, w * s, i as f32 * 10.0 * s, 10.2 * s, shade(wall, 1.0 - 0.02 * i as f32));
    }
    yaw_box(iso, x, y + 0.42 * s, 0.0, 0.22 * s, 0.05, 0.0, 9.0 * s, (0.46, 0.30, 0.18));
    gable_roof(iso, x, y, 0.0, 0.70 * s, 0.70 * s, 40.0 * s, 11.0 * s, (0.52, 0.25, 0.20));
    let hub = proj(iso, x, y + 0.36 * s, 37.0 * s);
    let z = iso.zoom * s;
    for i in 0..4 {
        let a = time * 0.7 + i as f32 * std::f32::consts::FRAC_PI_2;
        let (d, n) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
        let (start, tip) = (hub + d * 5.0 * z, hub + d * 29.0 * z);
        quad(start, tip, tip + n * 6.5 * z, start + n * 6.5 * z, rgb((0.97, 0.95, 0.88), 0.95));
        draw_line(hub.x, hub.y, tip.x, tip.y, 1.6 * z, rgb((0.40, 0.27, 0.16), 1.0));
    }
    draw_circle(hub.x, hub.y, 2.6 * z, rgb((0.35, 0.24, 0.15), 1.0));
}

/// Geschenkkiste mit Schleife (auch für Dinge ohne eigenes Modell).
fn draw_gift(x: f32, y: f32, color: Rgb, iso: &Iso) {
    shadow(iso, x, y, 0.28, 0.18);
    yaw_box(iso, x, y, 0.3, 0.42, 0.42, 0.0, 12.0, color);
    yaw_box(iso, x, y, 0.3, 0.08, 0.44, 0.0, 12.5, (0.98, 0.92, 0.7));
    yaw_box(iso, x, y, 0.3, 0.44, 0.08, 0.0, 12.5, (0.98, 0.92, 0.7));
    dot(iso, x, y, 15.0, 3.0, (0.98, 0.92, 0.7), 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(status: PlotStatus) -> Model<'static> {
        Model { id: "wheat", kind: &ItemKind::Plant, x: 0.5, y: 0.5, w: 1, h: 1, status, genome: None }
    }

    #[test]
    fn progress_follows_the_growth_status() {
        assert_eq!(model(PlotStatus::Growing { percent: 40 }).progress(), 0.4);
        assert_eq!(model(PlotStatus::Ready).progress(), 1.0);
        assert_eq!(model(PlotStatus::Hungry).progress(), 1.0);
    }

    #[test]
    fn only_ready_objects_are_ripe() {
        assert!(model(PlotStatus::Ready).ripe());
        assert!(!model(PlotStatus::Growing { percent: 99 }).ripe());
        assert!(!model(PlotStatus::Hungry).ripe());
    }

    const ANIMALS: [&str; 12] =
        ["chicken", "rabbit", "sheep", "cow", "goat", "pig", "duck", "goose", "turkey", "horse", "llama", "donkey"];

    #[test]
    fn animals_stay_inside_their_pen() {
        for id in ANIMALS {
            for side in [1.0_f32, 2.0, 3.0] {
                let style = classify::animal_style(id);
                let fit = pen_fit(&style, side, side);
                let half = 0.5 * plan_length(style.plan) * fit.size;
                // Laufbahn plus halbe Tierlänge bleibt diesseits des Zauns
                assert!(fit.walk_x + half <= 0.5 * side - PEN_FENCE + 0.031, "{id} ragt aus dem {side}er-Gehege");
                assert!(plan_length(style.plan) * fit.size <= PEN_MAX_SHARE * side + 1e-4, "{id} zu groß");
            }
        }
    }

    #[test]
    fn big_animals_stay_bigger_than_small_ones() {
        let len = |id: &str, side: f32| {
            let st = classify::animal_style(id);
            plan_length(st.plan) * pen_fit(&st, side, side).size
        };
        for side in [1.0, 2.0] {
            assert!(len("horse", side) > len("sheep", side));
            assert!(len("cow", side) > len("sheep", side));
            assert!(len("sheep", side) > len("chicken", side));
            assert!(len("horse", 2.0) > len("horse", 1.0), "größeres Gehege, etwas größeres Tier");
        }
    }

    #[test]
    fn mixing_colors_interpolates() {
        assert_eq!(mix((0.0, 0.0, 0.0), (1.0, 1.0, 1.0), 0.25), (0.25, 0.25, 0.25));
    }
}
