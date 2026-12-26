//! Zeichnen der Platte: Tisch-Schatten, Holzrand, Rasen, Gleise, Zug. Elemente: `draw_elements`.

use std::collections::HashMap;
use std::sync::Arc;

use farm_core::GardenLayout;
use macroquad::prelude::*;

use super::draw_elements::{crate_color, draw_car, draw_element, Car, MAX_CRATES};
use super::light;
use super::theme::{Palette, Rgb};
use super::{generate, Element, Kind, Scene};
use farm_folk::agent::Agent;
use farm_folk::brain::TrainInfo;
use farm_folk::train::TrainSim;
use crate::iso::Iso;

const BOARD_THICKNESS: f32 = 18.0;
/// Höhe der Grasnarbe an der Plattenkante (Pixel bei Zoom 1).
const TURF_LIP: f32 = 3.0;
/// Grundfarbe der Erde; die Bänder nach unten werden daraus abgedunkelt.
const SOIL: Rgb = (0.44, 0.30, 0.19);
/// Die Erdschichten von oben nach unten: (Anteil der Plattendicke, Helligkeit).
const SOIL_BANDS: [(f32, f32); 3] = [(0.30, 0.62), (0.34, 0.48), (0.36, 0.34)];
const CAR_GAP: f32 = 0.14;
/// (Länge, Farbe) der Wagen, Lok zuerst
const TRAIN: [(f32, Rgb); 4] = [(0.95, (0.16, 0.17, 0.21)), (0.8, (0.72, 0.20, 0.16)), (0.8, (0.22, 0.42, 0.66)), (0.8, (0.86, 0.66, 0.20))];

pub fn rgb(c: Rgb, alpha: f32) -> Color {
    Color::new(c.0, c.1, c.2, alpha)
}

pub fn shade(c: Rgb, factor: f32) -> Rgb {
    ((c.0 * factor).min(1.0), (c.1 * factor).min(1.0), (c.2 * factor).min(1.0))
}

/// Bildschirmpunkt zu Gartenkoordinaten (gx, gy) in Höhe `z` (Pixel bei Zoom 1) über dem Boden.
pub fn proj(iso: &Iso, gx: f32, gy: f32, z: f32) -> Vec2 {
    let (sx, sy) = iso.to_screen(gx, gy);
    vec2(sx, sy - z * iso.zoom)
}

pub fn quad(a: Vec2, b: Vec2, c: Vec2, d: Vec2, color: Color) {
    draw_triangle(a, b, c, color);
    draw_triangle(a, c, d, color);
}

pub fn polygon(points: &[Vec2], color: Color) {
    if points.len() < 3 {
        return;
    }
    let center = points.iter().fold(Vec2::ZERO, |acc, p| acc + *p) / points.len() as f32;
    for i in 0..points.len() {
        draw_triangle(center, points[i], points[(i + 1) % points.len()], color);
    }
}

/// Zwischenspeicher je Layout: die Szenerie und ihr Zug (der Zug fährt weiter, auch wenn man wegschaut).
#[derive(Default)]
pub struct Scenery {
    scenes: HashMap<usize, Arc<Scene>>,
    trains: HashMap<usize, TrainSim>,
}

/// Etwas, das in die Tiefensortierung des Gartens gehört.
pub enum Item<'a> {
    Element(&'a Element),
    Car(Car),
    Figure(Box<Agent>),
}

impl Item<'_> {
    /// Standort im Garten (Gartenkoordinaten); die Tiefe ergibt sich daraus erst bei der Ansicht (`Iso::depth`).
    pub fn pos(&self) -> (f32, f32) {
        match self {
            Item::Element(e) => (e.x, e.y),
            Item::Car(c) => (c.x, c.y),
            Item::Figure(a) => a.pos,
        }
    }
}

impl Scenery {
    /// Die Szenerie zum Layout; wird beim ersten Aufruf gebaut. Der `Arc` erlaubt, sie während des Zeichnens zu halten.
    pub fn ensure(&mut self, layout_index: usize, layout: &GardenLayout) -> Arc<Scene> {
        if !self.scenes.contains_key(&layout_index) {
            let scene = generate(layout_index, layout);
            let station_s = scene.elements.iter().find(|e| e.kind == Kind::Station).map_or(0.0, |e| scene.track.project(e.x, e.y));
            let lengths: Vec<f32> = TRAIN.iter().map(|(l, _)| *l).collect();
            let start = scene.track.length() * 0.6;
            self.trains.insert(layout_index, TrainSim::new(scene.track.clone(), station_s, &lengths, CAR_GAP, start));
            self.scenes.insert(layout_index, Arc::new(scene));
        }
        self.scenes[&layout_index].clone()
    }

    /// Lässt den Zug dieses Gartens `dt` Sekunden weiterfahren.
    pub fn update(&mut self, layout_index: usize, dt: f32) {
        if let Some(train) = self.trains.get_mut(&layout_index) {
            train.update(dt);
        }
    }

    pub fn train_info(&self, layout_index: usize) -> Option<TrainInfo> {
        self.trains.get(&layout_index).map(|t| TrainInfo { state: t.state() })
    }

    /// Wagen des Zuges in Fahrtreihenfolge (Lok zuerst).
    /// Wagen des Zuges; `cargo` (Kennungen offener Auftragswaren) kommt als Kisten auf den letzten Wagen.
    pub fn cars(&self, layout_index: usize, cargo: &[String]) -> Vec<Car> {
        let Some(train) = self.trains.get(&layout_index) else { return Vec::new() };
        let mut offset = 0.0;
        TRAIN
            .iter()
            .enumerate()
            .map(|(index, (length, color))| {
                let p = train.car_point(offset, *length);
                offset += length + CAR_GAP;
                let loaded = index == TRAIN.len() - 1;
                let mut crates = [None; MAX_CRATES];
                if loaded {
                    for (slot, id) in crates.iter_mut().zip(cargo) {
                        *slot = Some(crate_color(id));
                    }
                }
                Car { x: p.x, y: p.y, yaw: p.angle, length: *length, color: *color, locomotive: index == 0, cargo: crates }
            })
            .collect()
    }
}

/// Alles, was mit dem Spielfeld tiefensortiert werden muss (ohne die Spielobjekte selbst).
pub fn scene_items(scene: &Scene, cars: Vec<Car>, people: Vec<Agent>) -> Vec<Item<'_>> {
    let mut items: Vec<Item> = scene.elements.iter().map(Item::Element).collect();
    items.extend(cars.into_iter().map(Item::Car));
    items.extend(people.into_iter().filter(Agent::is_visible).map(|a| Item::Figure(Box::new(a))));
    items
}

pub fn draw_item(item: &Item, scene: &Scene, iso: &Iso, time: f32) {
    match item {
        Item::Element(e) => draw_element(e, &scene.theme.palette(), scene.theme, iso, time),
        Item::Car(c) => draw_car(c, iso, time),
        Item::Figure(a) => super::figures::draw_figure(a, iso, time),
    }
}

/// Ansicht, in der die ganze Platte in einen Bereich passt (auch beim Drehen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub origin: (f32, f32),
    pub zoom: f32,
    /// Drehpunkt (Mitte der Platte)
    pub pivot: (f32, f32),
}

/// Zoom und Ursprung, damit die Platte in `area` (x, y, Breite, Höhe) passt, und zwar bei jedem
/// Drehwinkel: es gilt der kleinste Zoom über eine Viertelumdrehung (die Form wiederholt sich danach).
pub fn fit_view(board: (f32, f32, f32, f32), area: (f32, f32, f32, f32), tile: (f32, f32)) -> View {
    let pivot = ((board.0 + board.2) / 2.0, (board.1 + board.3) / 2.0);
    let corners = [(board.0, board.1), (board.2, board.1), (board.0, board.3), (board.2, board.3)];
    let mut zoom = f32::MAX;
    for step in 0..=6 {
        let unit = Iso { angle: std::f32::consts::FRAC_PI_2 * step as f32 / 6.0, pivot, ..Iso::new(tile.0, tile.1, (0.0, 0.0), 1.0) };
        let pts: Vec<(f32, f32)> = corners.iter().map(|&(x, y)| unit.to_screen(x, y)).collect();
        let (min_x, max_x) = pts.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
        let (min_y, max_y) = pts.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1 + BOARD_THICKNESS)));
        zoom = zoom.min((area.2 / (max_x - min_x)).min(area.3 / (max_y - min_y)));
    }
    let zoom = (zoom * 0.97).clamp(0.3, 1.6);
    // Der Drehpunkt liegt immer in der Bereichsmitte (etwas höher wegen der Plattendicke).
    let at_zero = Iso { pivot, ..Iso::new(tile.0, tile.1, (0.0, 0.0), zoom) }.to_screen(pivot.0, pivot.1);
    let origin = (area.0 + area.2 / 2.0 - at_zero.0, area.1 + area.3 / 2.0 - BOARD_THICKNESS * zoom / 2.0 - at_zero.1);
    View { origin, zoom, pivot }
}

/// Platte mit Schatten, Erdschichten, Rasenrand, Rasen, Flockung und Gleisen.
pub fn draw_base(scene: &Scene, iso: &Iso, time: f32) {
    let (x0, y0, x1, y1) = scene.board;
    let pal = scene.theme.palette();
    let (a, b, c, d) = (proj(iso, x0, y0, 0.0), proj(iso, x1, y0, 0.0), proj(iso, x1, y1, 0.0), proj(iso, x0, y1, 0.0));
    let corners = [a, b, c, d];

    draw_board_shadow(iso, corners);
    draw_soil_edges(iso, corners, &pal);
    // Rasenfläche
    quad(a, b, c, d, rgb(pal.grass, 1.0));
    draw_mowing_pattern(scene, iso, &pal);
    // Wiese: Flecken, Halme und ein paar Blümchen – alles fest aus dem Ort, also immer gleich.
    for (i, s) in scene.specks.iter().enumerate() {
        let p = proj(iso, s.x, s.y, 0.0);
        let color = match s.shade {
            0 => rgb(pal.grass_light, 0.55),
            1 => rgb(pal.grass_dark, 0.55),
            _ => Color::new(1.0, 1.0, 0.9, 0.18),
        };
        draw_rectangle(p.x, p.y, 2.0 * iso.zoom, 1.5 * iso.zoom, color);
        if i % 6 == 3 {
            draw_lawn_detail(s.x, s.y, i as u32, &pal, iso, time);
        }
    }
    super::ambient::draw_cloud_shadows(scene, iso, time);
    draw_rails(scene, iso);
}

/// Grasbüschel oder ein kleines Blümchen auf der Wiese; weht im Wind. Feste Zahl aus dem Ort,
/// deshalb sieht die Wiese bei jedem Start gleich aus.
fn draw_lawn_detail(gx: f32, gy: f32, seed: u32, pal: &Palette, iso: &Iso, time: f32) {
    let z = iso.zoom;
    let p = proj(iso, gx, gy, 0.0);
    let roll = ((gx * 12.9898 + gy * 78.233 + seed as f32 * 3.71).sin() * 43_758.545).fract().abs();
    let sway = (time * 1.4 + gx * 1.7 + gy * 2.3).sin() * 1.1 * z;
    if roll < 0.16 {
        let c: Rgb = match seed % 3 {
            0 => (0.98, 0.88, 0.35),
            1 => (0.98, 0.98, 0.95),
            _ => (0.90, 0.55, 0.75),
        };
        let h = (3.0 + 9.0 * roll) * z;
        draw_line(p.x, p.y, p.x + sway, p.y - h, 1.0 * z, rgb(shade(pal.grass_dark, 0.85), 1.0));
        draw_circle(p.x + sway, p.y - h, 1.6 * z, rgb(c, 1.0));
        draw_circle(p.x + sway, p.y - h, 0.7 * z, rgb((0.99, 0.92, 0.5), 1.0));
        return;
    }
    for (k, lean) in [(-0.55_f32, -1.0_f32), (0.0, 0.0), (0.55, 1.0)] {
        let h = (3.5 + 6.0 * roll + 2.0 * (k + 1.0)) * z;
        let tip = vec2(p.x + (k + lean * 0.7) * z + sway, p.y - h);
        let col = if lean < 0.0 { shade(pal.grass_dark, 0.85) } else { shade(pal.grass_light, 1.05) };
        draw_line(p.x + k * z, p.y, tip.x, tip.y, 1.2 * z, rgb(col, 0.95));
    }
}

/// Weicher Wurfschatten der Platte auf dem Boden: er fällt vom Licht weg und wird nachts schwach.
fn draw_board_shadow(iso: &Iso, corners: [Vec2; 4]) {
    let light = light::current();
    let (dx, dy) = light.shadow_dir;
    let origin = proj(iso, 0.0, 0.0, 0.0);
    let dir = proj(iso, dx, dy, 0.0) - origin;
    let dir = if dir.length() > 1e-4 { dir.normalize() } else { vec2(0.0, 1.0) };
    let strength = light.shadow_strength.clamp(0.0, 1.0);
    // Ein Stück in Lichtrichtung versetzt, damit der Schatten nicht wie ein zweiter Boden wirkt.
    let along = dir * 6.0 * iso.zoom;
    let down = vec2(0.0, BOARD_THICKNESS * 0.55 * iso.zoom);
    for (grow, alpha) in [(30.0, 0.07), (20.0, 0.09), (11.0, 0.11), (4.0, 0.13)] {
        let g = grow * iso.zoom;
        let off = along + down;
        quad(
            corners[0] + off + vec2(0.0, -g),
            corners[1] + off + vec2(g, 0.0),
            corners[2] + off + vec2(0.0, g),
            corners[3] + off + vec2(-g, 0.0),
            Color::new(0.02, 0.04, 0.03, (alpha * strength).clamp(0.0, 1.0)),
        );
    }
}

/// Erdschichten an den zwei zum Betrachter zeigenden Kanten: Grasnarbe, dann Erde nach unten dunkler.
fn draw_soil_edges(iso: &Iso, corners: [Vec2; 4], pal: &Palette) {
    let bottom = (0..4).max_by(|&i, &j| corners[i].y.total_cmp(&corners[j].y)).unwrap_or(2);
    for neighbour in [(bottom + 3) % 4, (bottom + 1) % 4] {
        let (p, q) = (corners[bottom], corners[neighbour]);
        // Die linke Seite liegt im Schatten der Sonne.
        let side = if q.x < p.x { 0.84 } else { 1.0 };
        let lip = TURF_LIP * iso.zoom;
        let depth = BOARD_THICKNESS * iso.zoom; // p ist die unterste Ecke, die Kante liegt also voll im Bild
        // Grasnarbe: der Rasen geht als schmale, dunklere Schicht über die Kante.
        quad(p, q, q + vec2(0.0, lip), p + vec2(0.0, lip), rgb(shade(pal.grass_dark, 0.8 * side), 1.0));
        let mut y = lip;
        for (share, brightness) in SOIL_BANDS {
            let h = depth * share;
            let color = shade(SOIL, brightness * side);
            quad(p + vec2(0.0, y), q + vec2(0.0, y), q + vec2(0.0, y + h + 0.5), p + vec2(0.0, y + h + 0.5), rgb(color, 1.0));
            y += h;
        }
        // Kantenlicht auf der Oberkante gibt dem Block Plastizität
        draw_line(p.x, p.y + 1.0, q.x, q.y + 1.0, (1.4 * iso.zoom).clamp(0.8, 2.6), Color::new(1.0, 1.0, 0.92, 0.14));
    }
}

/// Dezentes Schachbrett wie frisch gemähter Rasen.
fn draw_mowing_pattern(scene: &Scene, iso: &Iso, pal: &super::theme::Palette) {
    let (x0, y0, x1, y1) = scene.board;
    let mut y = y0.floor();
    while y < y1 {
        let mut x = x0.floor();
        while x < x1 {
            if ((x + y) as i32).rem_euclid(2) == 0 {
                let (cx0, cy0, cx1, cy1) = (x.max(x0), y.max(y0), (x + 1.0).min(x1), (y + 1.0).min(y1));
                quad(proj(iso, cx0, cy0, 0.0), proj(iso, cx1, cy0, 0.0), proj(iso, cx1, cy1, 0.0), proj(iso, cx0, cy1, 0.0), rgb(pal.grass_light, 0.16));
            }
            x += 1.0;
        }
        y += 1.0;
    }
}

fn draw_rails(scene: &Scene, iso: &Iso) {
    let pts = scene.track.points();
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-4 {
            continue;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (nx, ny) = (-uy, ux);
        // Schotterbett
        quad(
            proj(iso, a.0 + nx * 0.27, a.1 + ny * 0.27, 0.0),
            proj(iso, b.0 + nx * 0.27, b.1 + ny * 0.27, 0.0),
            proj(iso, b.0 - nx * 0.27, b.1 - ny * 0.27, 0.0),
            proj(iso, a.0 - nx * 0.27, a.1 - ny * 0.27, 0.0),
            rgb((0.58, 0.53, 0.47), 1.0),
        );
        // Schwellen
        let mut s = 0.04;
        while s < len {
            let (cx, cy) = (a.0 + ux * s, a.1 + uy * s);
            quad(
                proj(iso, cx - ux * 0.03 + nx * 0.2, cy - uy * 0.03 + ny * 0.2, 0.0),
                proj(iso, cx + ux * 0.03 + nx * 0.2, cy + uy * 0.03 + ny * 0.2, 0.0),
                proj(iso, cx + ux * 0.03 - nx * 0.2, cy + uy * 0.03 - ny * 0.2, 0.0),
                proj(iso, cx - ux * 0.03 - nx * 0.2, cy - uy * 0.03 - ny * 0.2, 0.0),
                rgb((0.32, 0.23, 0.15), 1.0),
            );
            s += 0.13;
        }
        // Schienen
        for side in [-0.11_f32, 0.11] {
            let (p, q) = (proj(iso, a.0 + nx * side, a.1 + ny * side, 0.5), proj(iso, b.0 + nx * side, b.1 + ny * side, 0.5));
            draw_line(p.x, p.y + 1.0, q.x, q.y + 1.0, 2.4 * iso.zoom, rgb((0.25, 0.25, 0.27), 0.6));
            draw_line(p.x, p.y, q.x, q.y, 1.8 * iso.zoom, rgb((0.80, 0.82, 0.85), 1.0));
        }
    }
}
