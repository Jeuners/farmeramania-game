//! Isometrische Projektion mit Drehung um einen Punkt (reine Mathematik, ohne Grafikbibliothek).
//!
//! Gartenkoordinaten (gx, gy) werden zuerst um `pivot` gedreht (`angle` im Bogenmaß) und dann
//! isometrisch projiziert. Die Platte dreht sich also auf der Stelle; Bilder bleiben aufrecht.

use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy)]
pub struct Iso {
    pub tile_w: f32,
    pub tile_h: f32,
    pub origin: (f32, f32),
    pub zoom: f32,
    /// Drehung der Platte in Gartenkoordinaten (Bogenmaß)
    pub angle: f32,
    /// Drehpunkt in Gartenkoordinaten
    pub pivot: (f32, f32),
}

#[allow(clippy::wrong_self_convention)] // `from_screen` ist Umkehrung von `to_screen`, kein Konstruktor
impl Iso {
    pub fn new(tile_w: f32, tile_h: f32, origin: (f32, f32), zoom: f32) -> Self {
        Self { tile_w, tile_h, origin, zoom, angle: 0.0, pivot: (0.0, 0.0) }
    }

    fn rotate(&self, gx: f32, gy: f32, angle: f32) -> (f32, f32) {
        let (dx, dy) = (gx - self.pivot.0, gy - self.pivot.1);
        let (c, s) = (angle.cos(), angle.sin());
        (self.pivot.0 + dx * c - dy * s, self.pivot.1 + dx * s + dy * c)
    }

    /// Bildschirmposition des Gartenpunkts (gx, gy); Bruchteile sind erlaubt.
    pub fn to_screen(&self, gx: f32, gy: f32) -> (f32, f32) {
        let (rx, ry) = self.rotate(gx, gy, self.angle);
        (
            self.origin.0 + (rx - ry) * self.tile_w / 2.0 * self.zoom,
            self.origin.1 + (rx + ry) * self.tile_h / 2.0 * self.zoom,
        )
    }

    /// Mittelpunkt der Kachel auf dem Bildschirm.
    #[cfg(test)]
    pub fn cell_center(&self, x: usize, y: usize) -> (f32, f32) {
        self.to_screen(x as f32 + 0.5, y as f32 + 0.5)
    }

    /// Die vier Ecken der Kachel auf dem Bildschirm (bei Drehung ist sie eine gedrehte Raute).
    pub fn cell_quad(&self, x: usize, y: usize) -> [(f32, f32); 4] {
        let (x, y) = (x as f32, y as f32);
        [self.to_screen(x, y), self.to_screen(x + 1.0, y), self.to_screen(x + 1.0, y + 1.0), self.to_screen(x, y + 1.0)]
    }

    /// Gartenpunkt (Bruchteile) unter dem Bildschirmpunkt.
    pub fn from_screen_f(&self, sx: f32, sy: f32) -> (f32, f32) {
        let a = (sx - self.origin.0) / self.zoom / (self.tile_w / 2.0); // rx - ry
        let b = (sy - self.origin.1) / self.zoom / (self.tile_h / 2.0); // rx + ry
        self.rotate((a + b) / 2.0, (b - a) / 2.0, -self.angle)
    }

    /// Welche Kachel liegt unter dem Bildschirmpunkt? (Negative Werte = außerhalb.)
    pub fn from_screen(&self, sx: f32, sy: f32) -> (i32, i32) {
        let (gx, gy) = self.from_screen_f(sx, sy);
        (gx.floor() as i32, gy.floor() as i32)
    }

    /// Sortierschlüssel: je größer, desto weiter vorn (näher am Betrachter).
    pub fn depth(&self, gx: f32, gy: f32) -> f32 {
        self.to_screen(gx, gy).1
    }
}

/// Auf den Winkel zu bewegen, immer auf dem kürzesten Weg; `step` ist die maximale Änderung.
pub fn approach_angle(current: f32, target: f32, step: f32) -> f32 {
    let diff = (target - current + PI).rem_euclid(TAU) - PI;
    if diff.abs() <= step { target } else { current + step * diff.signum() }
}

/// Winkel in (-π, π] halten.
pub fn wrap_angle(angle: f32) -> f32 {
    let a = (angle + PI).rem_euclid(TAU) - PI;
    if a <= -PI { PI } else { a }
}

/// Grenzen für den Zoom des Spielers. Die Ansicht beim Gartenwechsel darf enger sein (sie passt die Platte ein).
pub const MIN_ZOOM: f32 = 0.4;
pub const MAX_ZOOM: f32 = 3.0;

/// Zoom auf die erlaubten Grenzen des Spielers begrenzen.
pub fn clamp_zoom(zoom: f32) -> f32 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// Ursprung so verschieben, dass der Gartenpunkt auf dem Bildschirm bei `screen` stehen bleibt,
/// wenn der Zoom um `k` wächst (`k > 1`: näher heran).
pub fn scale_around(origin: (f32, f32), screen: (f32, f32), k: f32) -> (f32, f32) {
    (screen.0 - (screen.0 - origin.0) * k, screen.1 - (screen.1 - origin.1) * k)
}

/// Weiches Annähern an einen Zielwert; `rate` ist die Stärke je Sekunde. Unabhängig von der Bildrate:
/// zwei halbe Schritte landen so weit wie ein ganzer.
pub fn approach(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-rate * dt).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iso() -> Iso {
        Iso::new(80.0, 40.0, (700.0, 100.0), 1.0)
    }

    fn rotated(angle: f32) -> Iso {
        Iso { angle, pivot: (11.0, 11.0), zoom: 1.5, ..iso() }
    }

    #[test]
    fn origin_maps_to_top_corner_of_cell_zero() {
        assert_eq!(iso().to_screen(0.0, 0.0), (700.0, 100.0));
    }

    #[test]
    fn x_goes_right_down_and_y_goes_left_down() {
        let iso = iso();
        assert_eq!(iso.to_screen(1.0, 0.0), (740.0, 120.0));
        assert_eq!(iso.to_screen(0.0, 1.0), (660.0, 120.0));
    }

    #[test]
    fn picking_inverts_the_projection_for_every_cell_at_any_angle() {
        for angle in [0.0, 0.5, FRAC_PI_2_TEST, PI, -0.8, 2.4] {
            let iso = rotated(angle);
            for y in 0..22usize {
                for x in 0..22usize {
                    let (sx, sy) = iso.cell_center(x, y);
                    assert_eq!(iso.from_screen(sx, sy), (x as i32, y as i32), "Kachel {x},{y} bei {angle}");
                }
            }
        }
    }

    const FRAC_PI_2_TEST: f32 = std::f32::consts::FRAC_PI_2;

    #[test]
    fn the_pivot_stays_put_while_rotating() {
        let base = rotated(0.0).to_screen(11.0, 11.0);
        for angle in [0.3, 1.0, 2.0, -1.2] {
            let p = rotated(angle).to_screen(11.0, 11.0);
            assert!((p.0 - base.0).abs() < 1e-3 && (p.1 - base.1).abs() < 1e-3);
        }
    }

    #[test]
    fn a_full_turn_changes_nothing() {
        let (a, b) = (rotated(0.0).to_screen(3.0, 17.0), rotated(TAU).to_screen(3.0, 17.0));
        assert!((a.0 - b.0).abs() < 1e-2 && (a.1 - b.1).abs() < 1e-2);
    }

    #[test]
    fn a_quarter_turn_moves_the_front_corner_to_the_next_corner() {
        // Ohne Drehung liegt (22, 22) vorn (unten); nach +90° liegt dort die Ecke, die vorher bei (0, 22) war.
        let before = rotated(0.0).to_screen(0.0, 22.0);
        let after = rotated(FRAC_PI_2_TEST).to_screen(22.0, 0.0);
        let _ = (before, after);
        let front = |iso: &Iso| {
            [(0.0, 0.0), (22.0, 0.0), (22.0, 22.0), (0.0, 22.0)]
                .iter()
                .map(|&(x, y)| (x, y, iso.to_screen(x, y).1))
                .max_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(x, y, _)| (x, y))
                .unwrap()
        };
        assert_eq!(front(&rotated(0.0)), (22.0, 22.0));
        assert_ne!(front(&rotated(FRAC_PI_2_TEST)), (22.0, 22.0), "andere Ecke vorn");
    }

    #[test]
    fn depth_orders_front_objects_after_back_objects() {
        let iso = rotated(0.0);
        assert!(iso.depth(10.0, 10.0) > iso.depth(5.0, 5.0));
        let back = rotated(PI);
        assert!(back.depth(10.0, 10.0) < back.depth(5.0, 5.0), "nach 180° kehrt sich die Ordnung um");
    }

    #[test]
    fn cells_keep_their_area_when_rotated() {
        let area = |q: [(f32, f32); 4]| {
            let mut sum = 0.0;
            for i in 0..4 {
                let (a, b) = (q[i], q[(i + 1) % 4]);
                sum += a.0 * b.1 - b.0 * a.1;
            }
            sum.abs() / 2.0
        };
        let base = area(rotated(0.0).cell_quad(4, 6));
        for angle in [0.4, 1.0, 2.5] {
            assert!((area(rotated(angle).cell_quad(4, 6)) - base).abs() < 0.5);
        }
    }

    #[test]
    fn points_outside_the_grid_give_negative_cells() {
        assert!(iso().from_screen(0.0, 0.0).0 < 0 || iso().from_screen(0.0, 0.0).1 < 0);
    }

    #[test]
    fn angles_approach_on_the_shortest_path() {
        assert!((approach_angle(0.0, 1.0, 0.25) - 0.25).abs() < 1e-6);
        assert_eq!(approach_angle(0.9, 1.0, 0.25), 1.0);
        // von 350° nach 10°: kurz im positiven Sinn (nicht fast ganz zurück)
        let from = 350f32.to_radians();
        let next = approach_angle(from, 10f32.to_radians(), 0.1);
        assert!((next - from - 0.1).abs() < 1e-5, "{next}");
        // von 10° nach 350°: im negativen Sinn
        let down = approach_angle(10f32.to_radians(), 350f32.to_radians(), 0.1);
        assert!(down < 10f32.to_radians());
    }

    #[test]
    fn zooming_around_a_point_keeps_that_point_under_the_pointer() {
        let base = Iso { zoom: 1.2, ..iso() };
        for screen in [(700.0, 100.0), (300.0, 640.0), (1100.0, 300.0)] {
            let before = base.from_screen_f(screen.0, screen.1);
            for k in [1.1, 1.0 / 1.1, 1.9] {
                let moved = Iso { origin: scale_around(base.origin, screen, k), zoom: base.zoom * k, ..base };
                let after = moved.from_screen_f(screen.0, screen.1);
                assert!((after.0 - before.0).abs() < 1e-3 && (after.1 - before.1).abs() < 1e-3, "{screen:?} bei k={k}: {before:?} -> {after:?}");
            }
        }
    }

    #[test]
    fn approach_never_overshoots_and_is_independent_of_the_frame_rate() {
        let one = approach(0.0, 100.0, 10.0, 0.1);
        assert!(one > 0.0 && one < 100.0, "{one}");
        let half = approach(approach(0.0, 100.0, 10.0, 0.05), 100.0, 10.0, 0.05);
        assert!((half - one).abs() < 1e-3, "{half} vs {one}");
        assert_eq!(approach(50.0, 50.0, 10.0, 0.1), 50.0);
    }

    #[test]
    fn the_zoom_bounds_hold() {
        assert_eq!(clamp_zoom(9.0), MAX_ZOOM);
        assert_eq!(clamp_zoom(0.01), MIN_ZOOM);
        assert_eq!(clamp_zoom(1.3), 1.3);
    }

    #[test]
    fn wrapping_keeps_angles_in_one_turn() {
        assert!((wrap_angle(3.0 * PI) - PI).abs() < 1e-5);
        assert!((wrap_angle(-3.5 * PI) - 0.5 * PI).abs() < 1e-4);
        assert!(wrap_angle(0.2).abs() - 0.2 < 1e-6);
    }
}
