//! Begehbares Gelände als Raster und Wegsuche (A*) mit Wegen, die bevorzugt werden.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::Pt;

/// Rasterauflösung in Kacheln.
pub const RES: f32 = 0.5;
const SQRT2: f32 = std::f32::consts::SQRT_2;
const MAX_EXPANSIONS: usize = 60_000;

#[derive(Debug, Clone)]
pub struct NavGrid {
    x0: f32,
    y0: f32,
    w: usize,
    h: usize,
    blocked: Vec<bool>,
    /// Kostenfaktor je Zelle (1 = Wiese, < 1 = Weg, > 1 = unbeliebt)
    cost: Vec<f32>,
}

#[derive(PartialEq)]
struct Node {
    f: f32,
    idx: usize,
}

impl Eq for Node {}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.total_cmp(&self.f).then_with(|| other.idx.cmp(&self.idx)) // Min-Heap
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn dist(a: Pt, b: Pt) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

impl NavGrid {
    /// Alles frei innerhalb von `bounds` (x0, y0, x1, y1); der Rand (eine Zelle) ist gesperrt.
    pub fn new(bounds: (f32, f32, f32, f32)) -> Self {
        let w = ((bounds.2 - bounds.0) / RES).ceil().max(3.0) as usize;
        let h = ((bounds.3 - bounds.1) / RES).ceil().max(3.0) as usize;
        let mut grid = Self { x0: bounds.0, y0: bounds.1, w, h, blocked: vec![false; w * h], cost: vec![1.0; w * h] };
        for ix in 0..w {
            for iy in 0..h {
                if ix == 0 || iy == 0 || ix + 1 == w || iy + 1 == h {
                    grid.blocked[iy * w + ix] = true;
                }
            }
        }
        grid
    }

    fn idx(&self, ix: usize, iy: usize) -> usize {
        iy * self.w + ix
    }

    pub fn cell_of(&self, p: Pt) -> Option<(usize, usize)> {
        let (fx, fy) = ((p.0 - self.x0) / RES, (p.1 - self.y0) / RES);
        if fx < 0.0 || fy < 0.0 {
            return None;
        }
        let (ix, iy) = (fx as usize, fy as usize);
        (ix < self.w && iy < self.h).then_some((ix, iy))
    }

    pub fn center(&self, ix: usize, iy: usize) -> Pt {
        (self.x0 + (ix as f32 + 0.5) * RES, self.y0 + (iy as f32 + 0.5) * RES)
    }

    pub fn is_free(&self, p: Pt) -> bool {
        self.cell_of(p).is_some_and(|(ix, iy)| !self.blocked[self.idx(ix, iy)])
    }

    /// Sperrt alle Zellen, deren Mitte näher als `r` am Punkt liegt.
    pub fn block_circle(&mut self, x: f32, y: f32, r: f32) {
        self.for_cells_near((x, y), r, |grid, i| grid.blocked[i] = true);
    }

    /// Sperrt einen Streifen um einen Linienzug (offen oder geschlossen: die Punkte werden der Reihe nach verbunden).
    pub fn block_polyline(&mut self, pts: &[Pt], half_width: f32, closed: bool) {
        self.for_segments(pts, closed, |grid, p| grid.for_cells_near(p, half_width, |g, i| g.blocked[i] = true));
    }

    /// Verändert die Kosten entlang eines Linienzugs (z. B. 0.5 für einen Fußweg).
    pub fn scale_cost_polyline(&mut self, pts: &[Pt], half_width: f32, factor: f32, closed: bool) {
        self.for_segments(pts, closed, |grid, p| grid.for_cells_near(p, half_width, |g, i| g.cost[i] = g.cost[i].min(factor.max(0.05)).max(0.05)));
    }

    /// Erhöht die Kosten entlang eines Linienzugs (unbeliebte Gegend, z. B. neben den Gleisen).
    pub fn raise_cost_polyline(&mut self, pts: &[Pt], half_width: f32, factor: f32, closed: bool) {
        self.for_segments(pts, closed, |grid, p| grid.for_cells_near(p, half_width, |g, i| g.cost[i] = g.cost[i].max(factor)));
    }

    /// Erhöht die Kosten um einen Punkt (unbeliebte Gegend, z. B. nahe den Gleisen).
    pub fn raise_cost_circle(&mut self, x: f32, y: f32, r: f32, factor: f32) {
        self.for_cells_near((x, y), r, |grid, i| grid.cost[i] = grid.cost[i].max(factor));
    }

    fn for_segments(&mut self, pts: &[Pt], closed: bool, mut f: impl FnMut(&mut Self, Pt)) {
        let n = pts.len();
        let count = if closed { n } else { n.saturating_sub(1) };
        for i in 0..count {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let steps = (dist(a, b) / (RES * 0.5)).ceil().max(1.0) as usize;
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                f(self, (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            }
        }
        if n == 1 {
            f(self, pts[0]);
        }
    }

    fn for_cells_near(&mut self, p: Pt, r: f32, mut f: impl FnMut(&mut Self, usize)) {
        let span = (r / RES).ceil() as i64 + 1;
        let Some((cx, cy)) = self.cell_of_clamped(p) else { return };
        for dy in -span..=span {
            for dx in -span..=span {
                let (ix, iy) = (cx as i64 + dx, cy as i64 + dy);
                if ix < 0 || iy < 0 || ix as usize >= self.w || iy as usize >= self.h {
                    continue;
                }
                let c = self.center(ix as usize, iy as usize);
                if dist(c, p) <= r {
                    let i = self.idx(ix as usize, iy as usize);
                    f(self, i);
                }
            }
        }
    }

    fn cell_of_clamped(&self, p: Pt) -> Option<(usize, usize)> {
        let (fx, fy) = ((p.0 - self.x0) / RES, (p.1 - self.y0) / RES);
        let (ix, iy) = (fx.floor().clamp(0.0, self.w as f32 - 1.0), fy.floor().clamp(0.0, self.h as f32 - 1.0));
        Some((ix as usize, iy as usize))
    }

    /// Nächster freier Punkt (Zellmitte) um `p`; `None`, wenn nichts frei ist.
    pub fn nearest_free(&self, p: Pt) -> Option<Pt> {
        if self.is_free(p) {
            return Some(p);
        }
        let (cx, cy) = self.cell_of_clamped(p)?;
        let mut best: Option<(f32, Pt)> = None;
        let max_ring = self.w.max(self.h);
        for ring in 1..=max_ring {
            let r = ring as i64;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let (ix, iy) = (cx as i64 + dx, cy as i64 + dy);
                    if ix < 0 || iy < 0 || ix as usize >= self.w || iy as usize >= self.h {
                        continue;
                    }
                    if !self.blocked[self.idx(ix as usize, iy as usize)] {
                        let c = self.center(ix as usize, iy as usize);
                        let d = dist(c, p);
                        if best.is_none_or(|(bd, _)| d < bd) {
                            best = Some((d, c));
                        }
                    }
                }
            }
            if best.is_some() {
                break; // ein Ring weiter ist nie näher als dieser Fund (bis auf Diagonalen; ausreichend genau)
            }
        }
        best.map(|(_, c)| c)
    }

    /// Sichtlinie frei? (tastet die Strecke in einem Fünftel der Zellbreite ab, damit keine Ecke geschnitten wird)
    pub fn line_free(&self, a: Pt, b: Pt) -> bool {
        let steps = (dist(a, b) / (RES * 0.2)).ceil().max(1.0) as usize;
        (0..=steps).all(|s| {
            let t = s as f32 / steps as f32;
            self.is_free((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
        })
    }

    /// Kürzester (kostengünstigster) Weg von `from` nach `to`; Start und Ziel werden auf freie Zellen gerückt.
    pub fn path(&self, from: Pt, to: Pt) -> Option<Vec<Pt>> {
        let start = self.nearest_free(from)?;
        let goal = self.nearest_free(to)?;
        let ((sx, sy), (gx, gy)) = (self.cell_of(start)?, self.cell_of(goal)?);
        let (s, g) = (self.idx(sx, sy), self.idx(gx, gy));
        let mut best = vec![f32::MAX; self.w * self.h];
        let mut came = vec![usize::MAX; self.w * self.h];
        let mut heap = BinaryHeap::new();
        best[s] = 0.0;
        heap.push(Node { f: 0.0, idx: s });
        let mut expansions = 0;
        while let Some(Node { idx, .. }) = heap.pop() {
            if idx == g {
                break;
            }
            expansions += 1;
            if expansions > MAX_EXPANSIONS {
                return None;
            }
            let (ix, iy) = (idx % self.w, idx / self.w);
            for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (nx, ny) = (ix as i64 + dx, iy as i64 + dy);
                if nx < 0 || ny < 0 || nx as usize >= self.w || ny as usize >= self.h {
                    continue;
                }
                let n = self.idx(nx as usize, ny as usize);
                if self.blocked[n] {
                    continue;
                }
                let diagonal = dx != 0 && dy != 0;
                if diagonal && (self.blocked[self.idx(ix, ny as usize)] || self.blocked[self.idx(nx as usize, iy)]) {
                    continue; // keine Ecken schneiden
                }
                let step = if diagonal { SQRT2 } else { 1.0 } * (self.cost[idx] + self.cost[n]) / 2.0;
                let candidate = best[idx] + step;
                if candidate < best[n] {
                    best[n] = candidate;
                    came[n] = idx;
                    let (ddx, ddy) = ((nx - gx as i64).abs() as f32, (ny - gy as i64).abs() as f32);
                    let h = (ddx + ddy + (SQRT2 - 2.0) * ddx.min(ddy)) * 0.05; // Wege dürfen sehr billig sein
                    heap.push(Node { f: candidate + h, idx: n });
                }
            }
        }
        if s != g && came[g] == usize::MAX {
            return None;
        }
        let mut cells = vec![g];
        let mut cur = g;
        while cur != s {
            cur = came[cur];
            cells.push(cur);
        }
        cells.reverse();
        let mut points: Vec<Pt> = cells.iter().map(|&i| self.center(i % self.w, i / self.w)).collect();
        points[0] = start;
        let last = points.len() - 1;
        points[last] = goal;
        Some(self.smooth(points))
    }

    /// Entfernt überflüssige Zwischenpunkte, wenn die Sicht frei ist (Weg bleibt auf billigen Zellen, wenn er dort lang geht).
    fn smooth(&self, points: Vec<Pt>) -> Vec<Pt> {
        if points.len() <= 2 {
            return points;
        }
        let mut out = vec![points[0]];
        let mut anchor = 0;
        while anchor < points.len() - 1 {
            let mut far = points.len() - 1;
            while far > anchor + 1 && !(self.line_free(points[anchor], points[far]) && self.line_cost(points[anchor], points[far]) <= self.polyline_cost(&points[anchor..=far]) * 1.05) {
                far -= 1;
            }
            out.push(points[far]);
            anchor = far;
        }
        out
    }

    fn cost_at(&self, p: Pt) -> f32 {
        self.cell_of(p).map_or(1.0, |(ix, iy)| self.cost[self.idx(ix, iy)])
    }

    fn line_cost(&self, a: Pt, b: Pt) -> f32 {
        let steps = (dist(a, b) / (RES * 0.5)).ceil().max(1.0) as usize;
        let len = dist(a, b);
        (0..=steps).map(|s| self.cost_at((a.0 + (b.0 - a.0) * s as f32 / steps as f32, a.1 + (b.1 - a.1) * s as f32 / steps as f32))).sum::<f32>() / (steps + 1) as f32 * len
    }

    fn polyline_cost(&self, pts: &[Pt]) -> f32 {
        pts.windows(2).map(|w| self.line_cost(w[0], w[1])).sum()
    }

    pub fn polyline_length(pts: &[Pt]) -> f32 {
        pts.windows(2).map(|w| dist(w[0], w[1])).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> NavGrid {
        NavGrid::new((0.0, 0.0, 20.0, 20.0))
    }

    #[test]
    fn an_empty_field_gives_a_straight_path() {
        let path = open().path((2.0, 2.0), (15.0, 12.0)).unwrap();
        assert_eq!(path.len(), 2, "nach dem Glätten nur Start und Ziel: {path:?}");
        let direct = dist((2.0, 2.0), (15.0, 12.0));
        assert!((NavGrid::polyline_length(&path) - direct).abs() < 0.8);
    }

    #[test]
    fn paths_go_around_obstacles_and_never_touch_them() {
        let mut g = open();
        g.block_circle(10.0, 10.0, 3.0);
        let path = g.path((3.0, 10.0), (17.0, 10.0)).unwrap();
        assert!(NavGrid::polyline_length(&path) > 14.5, "Umweg nötig");
        for w in path.windows(2) {
            assert!(g.line_free(w[0], w[1]), "Teilstück {w:?} läuft durch ein Hindernis");
        }
    }

    #[test]
    fn a_blocked_goal_is_moved_to_the_nearest_free_point() {
        let mut g = open();
        g.block_circle(10.0, 10.0, 2.0);
        let path = g.path((3.0, 3.0), (10.0, 10.0)).unwrap();
        let end = *path.last().unwrap();
        assert!(g.is_free(end));
        assert!(dist(end, (10.0, 10.0)) < 3.0);
    }

    #[test]
    fn a_walled_in_goal_has_no_path() {
        let mut g = open();
        g.block_polyline(&[(8.0, 8.0), (12.0, 8.0), (12.0, 12.0), (8.0, 12.0)], 0.6, true);
        assert!(g.path((2.0, 2.0), (10.0, 10.0)).is_none() || !g.line_free((2.0, 2.0), (10.0, 10.0)));
        // ein Ziel INNERHALB der Mauer wird auf den nächsten freien Punkt gerückt; der liegt innen: nicht erreichbar
        assert!(g.path((2.0, 2.0), (10.0, 10.0)).is_none());
    }

    #[test]
    fn paths_prefer_cheap_footpaths_even_when_slightly_longer() {
        let mut g = open();
        // Fußweg als Umweg über (10, 3)
        let way = [(2.0, 10.0), (4.0, 3.0), (16.0, 3.0), (18.0, 10.0)];
        g.scale_cost_polyline(&way, 0.4, 0.2, false);
        let path = g.path((2.0, 10.0), (18.0, 10.0)).unwrap();
        assert!(path.iter().any(|p| p.1 < 5.0), "folgt dem billigen Weg: {path:?}");
    }

    #[test]
    fn unpleasant_areas_are_avoided_when_possible() {
        let mut g = open();
        g.raise_cost_circle(10.0, 10.0, 3.0, 6.0);
        let path = g.path((2.0, 10.0), (18.0, 10.0)).unwrap();
        assert!(path.iter().any(|p| (p.1 - 10.0).abs() > 2.0), "weicht der teuren Gegend aus");
    }

    #[test]
    fn points_outside_the_board_are_not_free() {
        let g = open();
        assert!(!g.is_free((-1.0, 5.0)) && !g.is_free((30.0, 5.0)));
        assert!(!g.is_free((0.1, 0.1)), "Rand ist gesperrt");
        assert!(g.is_free((10.0, 10.0)));
    }

    #[test]
    fn polylines_block_a_strip_around_them() {
        let mut g = open();
        g.block_polyline(&[(5.0, 5.0), (15.0, 5.0)], 0.5, false);
        assert!(!g.is_free((10.0, 5.0)) && !g.is_free((10.0, 5.4)));
        assert!(g.is_free((10.0, 7.0)));
    }

    #[test]
    fn the_path_is_deterministic() {
        let mut g = open();
        g.block_circle(10.0, 10.0, 3.0);
        assert_eq!(g.path((3.0, 10.0), (17.0, 10.0)), g.path((3.0, 10.0), (17.0, 10.0)));
    }
}
