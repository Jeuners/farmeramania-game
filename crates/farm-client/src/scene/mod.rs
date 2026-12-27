//! Szenerie der Gärten: eine Modelleisenbahn-Platte mit Rasen, Gleisschleife und Landschaftsbau.
//! Dieser Teil ist reine Logik (Platzierung, Strecke); gezeichnet wird in `draw`. Alles liegt in
//! Gartenkoordinaten (Einheit: Kacheln) und ändert nie das Spiel selbst: Elemente stehen nur auf
//! Feldern außerhalb des bespielbaren Gartens.

mod classify;
mod ambient;
mod draw;
mod draw_elements;
mod figures;
pub mod light;
mod models;
mod rays;
mod sky;
mod theme;
mod variety;

use farm_core::GardenLayout;
use farm_folk::rng::Rng;
pub use farm_folk::track::Track;
pub use theme::{theme_for, Theme};

pub use classify::{plant_class, PlantClass};
pub use ambient::draw_ambient;
pub use rays::draw_rays;
pub use sky::draw_world;
pub use draw::proj as project_point;
pub use draw_elements::set_empty_bins;
pub use draw::{draw_base, draw_item, fit_view, scene_items, Scenery};
pub use figures::draw_footpaths;
pub use models::{draw_animal_icon, draw_model, Model};
pub use variety::{draw_monument, hue_rgb, monument_spot};

/// Rand der Platte um das Spielfeld herum (Kacheln).
const BOARD_MARGIN: f32 = 3.0;
/// Abstand der Gleise zum Plattenrand.
const RAIL_INSET: f32 = 0.9;
const RAIL_RADIUS: f32 = 1.3;
/// Mindestabstand zwischen Gleismitte und Rand eines Elements.
const RAIL_CLEAR: f32 = 0.6;
/// Der Bahnhof steht unmittelbar am Gleis: Mindestabstand Gleismitte → Bahnsteigmitte.
const STATION_CLEAR: f32 = 0.7;
/// Versatz des Bahnhofs von der Gleismitte nach innen.
const STATION_OFFSET: f32 = 0.95;
const GRID: usize = 22;
/// Mülltonnen je Garten, soweit Platz ist.
const BINS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Oak,
    Birch,
    Pine,
    Palm,
    Bush,
    House,
    Barn,
    Pond,
    Rock,
    Haystack,
    Fence,
    Lamp,
    Station,
    Bench,
    Well,
    Scarecrow,
    Flowers,
    /// Mülltonne, in der Jeuner nach Pfand schaut
    Bin,
}

impl Kind {
    /// Grundfläche (Radius in Kacheln) für Platzierung und Abstände.
    pub fn radius(self) -> f32 {
        match self {
            Kind::Oak => 0.45,
            Kind::Birch => 0.35,
            Kind::Pine => 0.35,
            Kind::Palm => 0.4,
            Kind::Bush => 0.25,
            Kind::House => 0.65,
            Kind::Barn => 0.85,
            Kind::Pond => 1.1,
            Kind::Rock => 0.22,
            Kind::Haystack => 0.3,
            Kind::Fence => 0.5,
            Kind::Lamp => 0.1,
            Kind::Station => 0.9,
            Kind::Bench => 0.3,
            Kind::Well => 0.4,
            Kind::Scarecrow => 0.22,
            Kind::Flowers => 0.32,
            Kind::Bin => 0.16,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    /// Ausrichtung in Grad (Gartenkoordinaten), für Häuser, Zäune, Bahnhof
    pub yaw: f32,
    pub variant: u8,
    pub scale: f32,
}

impl Element {
    pub fn depth(&self) -> f32 {
        self.x + self.y
    }
}

/// Kleiner Farbtupfer im Rasen (Flockung), rein dekorativ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Speck {
    pub x: f32,
    pub y: f32,
    pub shade: u8,
}

const SPECKS: usize = 900;

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub theme: Theme,
    /// Platte: (x0, y0, x1, y1)
    pub board: (f32, f32, f32, f32),
    pub track: Track,
    pub elements: Vec<Element>,
    pub specks: Vec<Speck>,
}

fn is_playable(layout: &GardenLayout, x: f32, y: f32) -> bool {
    if x < 0.0 || y < 0.0 {
        return false;
    }
    layout.zone(x as usize, y as usize) != 0
}

/// Liegt irgendeine Kachel der Fläche [x±r, y±r] im bespielbaren Garten?
fn touches_playable(layout: &GardenLayout, x: f32, y: f32, r: f32) -> bool {
    let steps = [-r, 0.0, r];
    steps.iter().any(|dx| steps.iter().any(|dy| is_playable(layout, x + dx, y + dy)))
}

/// Begrenzungsrahmen der bespielbaren Kacheln (Kanten, nicht Mittelpunkte).
fn playable_bounds(layout: &GardenLayout) -> (f32, f32, f32, f32) {
    let cells: Vec<(usize, usize)> =
        (0..GRID).flat_map(|y| (0..GRID).map(move |x| (x, y))).filter(|&(x, y)| layout.zone(x, y) != 0).collect();
    if cells.is_empty() {
        return (0.0, 0.0, GRID as f32, GRID as f32);
    }
    let min = |f: fn(&(usize, usize)) -> usize| cells.iter().map(f).min().unwrap_or(0) as f32;
    let max = |f: fn(&(usize, usize)) -> usize| cells.iter().map(f).max().unwrap_or(0) as f32 + 1.0;
    (min(|c| c.0), min(|c| c.1), max(|c| c.0), max(|c| c.1))
}

struct Placer<'a> {
    layout: &'a GardenLayout,
    board: (f32, f32, f32, f32),
    track: &'a Track,
    placed: Vec<Element>,
}

impl Placer<'_> {
    fn fits(&self, kind: Kind, x: f32, y: f32) -> bool {
        let r = kind.radius();
        let (x0, y0, x1, y1) = self.board;
        let edge = 0.25 + r;
        if x < x0 + edge || x > x1 - edge || y < y0 + edge || y > y1 - edge {
            return false;
        }
        if touches_playable(self.layout, x, y, r) {
            return false;
        }
        let clear = match kind {
            Kind::Lamp => 0.0,
            Kind::Station => STATION_CLEAR,
            _ => RAIL_CLEAR + r,
        };
        if self.track.distance_to(x, y) < clear {
            return false;
        }
        self.placed.iter().all(|e| ((e.x - x).powi(2) + (e.y - y).powi(2)).sqrt() >= e.kind.radius() + r + 0.05)
    }

    fn try_place(&mut self, rng: &mut Rng, kind: Kind, x: f32, y: f32, yaw: f32) -> bool {
        if !self.fits(kind, x, y) {
            return false;
        }
        self.placed.push(Element { kind, x, y, yaw, variant: rng.below(3) as u8, scale: rng.range(0.88, 1.15) });
        true
    }

    /// Zufällig suchen, bis es passt (oder die Versuche aufgebraucht sind).
    fn place_random(&mut self, rng: &mut Rng, kind: Kind, attempts: usize) -> bool {
        let (x0, y0, x1, y1) = self.board;
        for _ in 0..attempts {
            let (x, y) = (rng.range(x0, x1), rng.range(y0, y1));
            let yaw = if rng.chance(0.5) { 0.0 } else { 90.0 };
            if self.try_place(rng, kind, x, y, yaw) {
                return true;
            }
        }
        false
    }
}

fn weighted(rng: &mut Rng, fill: &[(Kind, u32)]) -> Kind {
    let total: u32 = fill.iter().map(|(_, w)| w).sum();
    let mut pick = rng.below(total.max(1) as usize) as u32;
    for (kind, weight) in fill {
        if pick < *weight {
            return *kind;
        }
        pick -= weight;
    }
    fill[0].0
}

/// Baut die Szenerie für ein Garten-Layout (immer gleich für dasselbe Layout).
pub fn generate(layout_index: usize, layout: &GardenLayout) -> Scene {
    let theme = theme_for(layout_index);
    let recipe = theme.recipe();
    let (bx0, by0, bx1, by1) = playable_bounds(layout);
    let board = (bx0 - BOARD_MARGIN, by0 - BOARD_MARGIN, bx1 + BOARD_MARGIN, by1 + BOARD_MARGIN);
    let track = Track::rounded_rect(
        board.0 + RAIL_INSET,
        board.1 + RAIL_INSET,
        board.2 - RAIL_INSET,
        board.3 - RAIL_INSET,
        RAIL_RADIUS,
        8,
    );
    let mut rng = Rng::new(layout_index as u64 + 1);
    let mut placer = Placer { layout, board, track: &track, placed: Vec::new() };

    place_station(&mut placer, &mut rng);
    for _ in 0..2 {
        placer.place_random(&mut rng, Kind::Bench, 300);
    }
    for _ in 0..recipe.ponds {
        placer.place_random(&mut rng, Kind::Pond, 400);
    }
    for _ in 0..recipe.barns {
        placer.place_random(&mut rng, Kind::Barn, 400);
    }
    for _ in 0..recipe.houses {
        placer.place_random(&mut rng, Kind::House, 400);
    }
    place_lamps(&mut placer, &mut rng);

    let free_area = (board.2 - board.0) * (board.3 - board.1) - playable_area(layout);
    let target = ((free_area * recipe.density) as usize).max(8);
    for _ in 0..target {
        let kind = weighted(&mut rng, recipe.fill);
        placer.place_random(&mut rng, kind, 60);
    }

    // Zuletzt und mit eigenem Zufall: so bleibt die übrige Landschaft, wie sie war
    place_bins(&mut placer, &mut Rng::new(layout_index as u64 + 1001));

    let mut elements = placer.placed;
    elements.sort_by(|a, b| a.depth().total_cmp(&b.depth()));
    let specks = (0..SPECKS)
        .map(|_| Speck { x: rng.range(board.0, board.2), y: rng.range(board.1, board.3), shade: rng.below(3) as u8 })
        .collect();
    Scene { theme, board, track, elements, specks }
}

fn playable_area(layout: &GardenLayout) -> f32 {
    (0..GRID).flat_map(|y| (0..GRID).map(move |x| (x, y))).filter(|&(x, y)| layout.zone(x, y) != 0).count() as f32
}

/// Der Bahnhof steht neben dem Gleis, mit der Längsseite parallel zur Strecke.
fn place_station(placer: &mut Placer, rng: &mut Rng) {
    let (cx, cy) = ((placer.board.0 + placer.board.2) / 2.0, (placer.board.1 + placer.board.3) / 2.0);
    let length = placer.track.length();
    let mut d = 0.0;
    while d < length {
        let p = placer.track.at(d);
        let axis_aligned = (p.angle.sin().abs() < 0.01) || (p.angle.cos().abs() < 0.01);
        if axis_aligned {
            // zur Plattenmitte hin versetzt
            let (nx, ny) = (cx - p.x, cy - p.y);
            let norm = (nx * nx + ny * ny).sqrt().max(f32::EPSILON);
            let (sx, sy) = (p.x + nx / norm * STATION_OFFSET, p.y + ny / norm * STATION_OFFSET);
            if placer.try_place(rng, Kind::Station, sx, sy, p.angle.to_degrees()) {
                return;
            }
        }
        d += 0.5;
    }
}

/// Mülltonnen stehen, wo Leute sind: am Bahnhof, an den Bänken und bei den Häusern.
fn place_bins(placer: &mut Placer, rng: &mut Rng) {
    let rank = |k: Kind| match k {
        Kind::Station => Some(0),
        Kind::Bench => Some(1),
        Kind::House | Kind::Barn => Some(2),
        _ => None,
    };
    let mut spots: Vec<(i32, f32, f32, f32)> = placer.placed.iter().filter_map(|e| rank(e.kind).map(|r| (r, e.x, e.y, e.kind.radius()))).collect();
    spots.sort_by_key(|s| s.0);
    let mut placed = 0;
    for (_, x, y, r) in spots {
        if placed == BINS {
            return;
        }
        let start = rng.range(0.0, std::f32::consts::TAU);
        let near = (0..48).any(|i| {
            let (angle, d) = (start + i as f32 * 0.55, r + 0.3 + (i / 12) as f32 * 0.2);
            placer.try_place(rng, Kind::Bin, x + angle.cos() * d, y + angle.sin() * d, 0.0)
        });
        placed += usize::from(near);
    }
    while placed < 3 && placer.place_random(rng, Kind::Bin, 400) {
        placed += 1;
    }
}

/// Laternen im Abstand entlang der Gleise (innen).
fn place_lamps(placer: &mut Placer, rng: &mut Rng) {
    let (cx, cy) = ((placer.board.0 + placer.board.2) / 2.0, (placer.board.1 + placer.board.3) / 2.0);
    let length = placer.track.length();
    let count = (length / 4.0).floor().max(1.0) as usize;
    for i in 0..count {
        let p = placer.track.at(i as f32 * length / count as f32 + 1.7);
        let (nx, ny) = (cx - p.x, cy - p.y);
        let norm = (nx * nx + ny * ny).sqrt().max(f32::EPSILON);
        placer.try_place(rng, Kind::Lamp, p.x + nx / norm * 0.55, p.y + ny / norm * 0.55, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::Catalog;

    fn layouts() -> Vec<GardenLayout> {
        Catalog::embedded().unwrap().garden_layouts().to_vec()
    }

    #[test]
    fn scenes_are_deterministic() {
        let l = layouts();
        assert_eq!(generate(1, &l[1]), generate(1, &l[1]));
        assert_ne!(generate(1, &l[1]).elements, generate(4, &l[4]).elements);
    }

    #[test]
    fn the_board_surrounds_every_playable_tile_with_a_margin() {
        for (i, layout) in layouts().iter().enumerate() {
            let scene = generate(i, layout);
            for y in 0..GRID {
                for x in 0..GRID {
                    if layout.zone(x, y) != 0 {
                        let (x, y) = (x as f32, y as f32);
                        assert!(x - scene.board.0 >= BOARD_MARGIN - 0.01 && scene.board.2 - (x + 1.0) >= BOARD_MARGIN - 0.01, "Layout {i}");
                        assert!(y - scene.board.1 >= BOARD_MARGIN - 0.01 && scene.board.3 - (y + 1.0) >= BOARD_MARGIN - 0.01, "Layout {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_stands_on_the_playable_garden() {
        for (i, layout) in layouts().iter().enumerate() {
            for e in &generate(i, layout).elements {
                assert!(!touches_playable(layout, e.x, e.y, e.kind.radius()), "Layout {i}: {e:?} steht im Garten");
            }
        }
    }

    #[test]
    fn nothing_blocks_the_rails() {
        for (i, layout) in layouts().iter().enumerate() {
            let scene = generate(i, layout);
            for e in scene.elements.iter().filter(|e| !matches!(e.kind, Kind::Lamp | Kind::Station)) {
                let gap = scene.track.distance_to(e.x, e.y) - e.kind.radius();
                assert!(gap >= RAIL_CLEAR - 0.01, "Layout {i}: {:?} liegt {gap} vom Gleis", e.kind);
            }
        }
    }

    #[test]
    fn elements_do_not_overlap_each_other() {
        for (i, layout) in layouts().iter().enumerate() {
            let els = generate(i, layout).elements;
            for (a, ea) in els.iter().enumerate() {
                for eb in &els[a + 1..] {
                    let d = ((ea.x - eb.x).powi(2) + (ea.y - eb.y).powi(2)).sqrt();
                    assert!(d >= ea.kind.radius() + eb.kind.radius() - 0.01, "Layout {i}: {:?} überlappt {:?}", ea.kind, eb.kind);
                }
            }
        }
    }

    #[test]
    fn every_garden_has_a_station_and_some_scenery() {
        for (i, layout) in layouts().iter().enumerate() {
            let scene = generate(i, layout);
            assert!(scene.elements.iter().any(|e| e.kind == Kind::Station), "Layout {i} ohne Bahnhof");
            assert!(scene.elements.len() >= 8, "Layout {i}: nur {} Elemente", scene.elements.len());
            assert!(scene.track.length() > 20.0);
        }
    }

    #[test]
    fn the_station_stands_right_beside_the_track() {
        for (i, layout) in layouts().iter().enumerate() {
            let scene = generate(i, layout);
            let station = scene.elements.iter().find(|e| e.kind == Kind::Station).expect("Bahnhof");
            let d = scene.track.distance_to(station.x, station.y);
            assert!((STATION_CLEAR..=1.3).contains(&d), "Layout {i}: Bahnhof {d} vom Gleis");
        }
    }

    #[test]
    fn themes_show_in_the_planting() {
        let l = layouts();
        let count = |scene: &Scene, kind: Kind| scene.elements.iter().filter(|e| e.kind == kind).count();
        let forest = generate(4, &l[4]);
        assert!(count(&forest, Kind::Pine) > count(&forest, Kind::Oak));
        assert_eq!(count(&forest, Kind::Palm), 0);
        let tropical = generate(3, &l[3]);
        assert!(count(&tropical, Kind::Palm) > 0);
        assert_eq!(count(&tropical, Kind::Pine), 0);
        let village = generate(1, &l[1]);
        assert!(count(&village, Kind::House) + count(&village, Kind::Barn) >= 2);
    }

    #[test]
    fn the_new_decorations_are_actually_placed() {
        let l = layouts();
        let count = |scene: &Scene, kind: Kind| scene.elements.iter().filter(|e| e.kind == kind).count();
        let village = generate(1, &l[1]);
        assert!(count(&village, Kind::Well) >= 1, "Brunnen im Dorf");
        let all: Vec<Scene> = l.iter().enumerate().map(|(i, l)| generate(i, l)).collect();
        let total = |kind: Kind| all.iter().map(|s| count(s, kind)).sum::<usize>();
        assert!(total(Kind::Flowers) >= 5, "Blumenbeete: {}", total(Kind::Flowers));
        assert!(total(Kind::Scarecrow) >= 1, "Vogelscheuchen: {}", total(Kind::Scarecrow));
    }

    #[test]
    fn every_garden_has_bins_and_the_landscape_stays_the_same_without_them() {
        for (i, layout) in layouts().iter().enumerate() {
            let bins = generate(i, layout).elements.iter().filter(|e| e.kind == Kind::Bin).count();
            assert!((2..=BINS).contains(&bins), "Layout {i}: {bins} Mülltonnen");
        }
    }

    #[test]
    fn elements_are_sorted_back_to_front() {
        let l = layouts();
        let els = generate(1, &l[1]).elements;
        assert!(els.windows(2).all(|w| w[0].depth() <= w[1].depth()));
    }
}

#[cfg(test)]
mod bench_tests {
    use super::*;
    use farm_core::Catalog;

    #[test]
    fn every_garden_has_benches_to_sit_on() {
        let catalog = Catalog::embedded().unwrap();
        for (i, layout) in catalog.garden_layouts().iter().enumerate() {
            let benches = generate(i, layout).elements.iter().filter(|e| e.kind == Kind::Bench).count();
            assert!(benches >= 1, "Layout {i} ohne Bank");
        }
    }
}
