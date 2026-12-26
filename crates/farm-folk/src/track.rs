//! Gleisschleife als geschlossener Linienzug in Gartenkoordinaten (Einheit: Kacheln).

use std::f32::consts::{FRAC_PI_2, PI};

/// Punkt auf der Strecke samt Fahrtrichtung (Winkel in Gartenkoordinaten, `atan2(dy, dx)`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackPoint {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    points: Vec<(f32, f32)>,
    /// `cum[i]` = Weglänge vom Start bis `points[i]`; der letzte Wert + Schluss-Segment ergibt `length`.
    cum: Vec<f32>,
    length: f32,
}

impl Track {
    /// Rechteck mit abgerundeten Ecken (im Uhrzeigersinn), `steps` Stützpunkte je Viertelkreis.
    pub fn rounded_rect(x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, steps: usize) -> Self {
        let r = radius.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        // (Mittelpunkt, Startwinkel) je Ecke: oben rechts, unten rechts, unten links, oben links
        let corners = [
            ((x1 - r, y0 + r), -FRAC_PI_2),
            ((x1 - r, y1 - r), 0.0),
            ((x0 + r, y1 - r), FRAC_PI_2),
            ((x0 + r, y0 + r), PI),
        ];
        let mut points = Vec::with_capacity(4 * (steps + 1));
        for ((cx, cy), start) in corners {
            for i in 0..=steps {
                let a = start + FRAC_PI_2 * i as f32 / steps as f32;
                points.push((cx + r * a.cos(), cy + r * a.sin()));
            }
        }
        Self::from_points(points)
    }

    fn from_points(points: Vec<(f32, f32)>) -> Self {
        let mut cum = Vec::with_capacity(points.len());
        let mut total = 0.0;
        for i in 0..points.len() {
            cum.push(total);
            total += dist(points[i], points[(i + 1) % points.len()]);
        }
        Self { points, cum, length: total }
    }

    pub fn length(&self) -> f32 {
        self.length
    }

    pub fn points(&self) -> &[(f32, f32)] {
        &self.points
    }

    /// Punkt bei Weglänge `distance`; läuft rundherum (auch negative Werte).
    pub fn at(&self, distance: f32) -> TrackPoint {
        let d = distance.rem_euclid(self.length);
        let i = self.cum.partition_point(|&c| c <= d).saturating_sub(1);
        let (a, b) = (self.points[i], self.points[(i + 1) % self.points.len()]);
        let seg = dist(a, b).max(f32::EPSILON);
        let t = ((d - self.cum[i]) / seg).clamp(0.0, 1.0);
        TrackPoint { x: a.0 + (b.0 - a.0) * t, y: a.1 + (b.1 - a.1) * t, angle: (b.1 - a.1).atan2(b.0 - a.0) }
    }

    /// Weglänge (ab Start) des Streckenpunkts, der `(x, y)` am nächsten liegt.
    pub fn project(&self, x: f32, y: f32) -> f32 {
        let mut best = (f32::MAX, 0.0);
        for i in 0..self.points.len() {
            let (a, b) = (self.points[i], self.points[(i + 1) % self.points.len()]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            let t = if len2 == 0.0 { 0.0 } else { (((x - a.0) * dx + (y - a.1) * dy) / len2).clamp(0.0, 1.0) };
            let d = dist((x, y), (a.0 + t * dx, a.1 + t * dy));
            if d < best.0 {
                best = (d, self.cum[i] + t * len2.sqrt());
            }
        }
        best.1
    }

    /// Kürzester Abstand eines Punktes zur Strecke.
    pub fn distance_to(&self, x: f32, y: f32) -> f32 {
        (0..self.points.len())
            .map(|i| point_segment((x, y), self.points[i], self.points[(i + 1) % self.points.len()]))
            .fold(f32::MAX, f32::min)
    }
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn point_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0);
    dist(p, (a.0 + t * dx, a.1 + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        Track::rounded_rect(0.0, 0.0, 10.0, 6.0, 1.5, 8)
    }

    #[test]
    fn length_matches_the_perimeter_of_a_rounded_rectangle() {
        let expected = 2.0 * (10.0 - 3.0) + 2.0 * (6.0 - 3.0) + 2.0 * PI * 1.5;
        assert!((track().length() - expected).abs() / expected < 0.01, "{} vs {expected}", track().length());
    }

    #[test]
    fn the_loop_is_closed_and_continuous() {
        let t = track();
        let p = t.points();
        let max_step = (0..p.len()).map(|i| dist(p[i], p[(i + 1) % p.len()])).fold(0.0, f32::max);
        assert!(max_step <= 7.1, "größter Schritt {max_step}"); // gerade Strecke 7
        let (start, end) = (t.at(0.0), t.at(t.length()));
        assert!((start.x - end.x).abs() < 1e-3 && (start.y - end.y).abs() < 1e-3);
    }

    #[test]
    fn positions_wrap_around_in_both_directions() {
        let t = track();
        let a = t.at(3.0);
        let b = t.at(3.0 + t.length());
        let c = t.at(3.0 - t.length());
        assert!((a.x - b.x).abs() < 1e-3 && (a.y - c.y).abs() < 1e-3);
    }

    #[test]
    fn every_point_lies_on_the_track() {
        let t = track();
        for i in 0..200 {
            let p = t.at(i as f32 * t.length() / 200.0);
            assert!(t.distance_to(p.x, p.y) < 1e-3);
        }
    }

    #[test]
    fn distance_to_measures_the_gap() {
        let t = track();
        assert!((t.distance_to(5.0, -2.0) - 2.0).abs() < 1e-3, "2 Einheiten über der oberen Geraden");
        assert!(t.distance_to(5.0, 3.0) > 2.9, "Mitte liegt weit weg");
    }

    #[test]
    fn projecting_a_point_gives_its_position_along_the_track() {
        let t = track();
        for i in 1..20 {
            let d = i as f32 * t.length() / 20.0;
            let p = t.at(d);
            let s = t.project(p.x, p.y);
            assert!((s - d).abs() < 0.05, "{s} statt {d}");
        }
    }

    #[test]
    fn heading_follows_the_straights() {
        let t = track();
        // Die Strecke beginnt in der Ecke oben rechts und läuft im Uhrzeigersinn: erst die rechte Gerade (nach +y) ...
        assert!((t.at(3.0).angle - FRAC_PI_2).abs() < 1e-3, "rechte Gerade zeigt nach +y");
        // ... dann die untere (nach -x) ...
        let bottom = 2.36 + 3.0 + 2.36 + 3.5;
        assert!((t.at(bottom).angle.abs() - PI).abs() < 1e-2, "untere Gerade zeigt nach -x");
        // ... und am Ende die obere nach +x.
        assert!(t.at(t.length() - 1.0).angle.abs() < 1e-3, "obere Gerade zeigt nach +x");
    }
}
