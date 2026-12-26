//! Kamera-Gefühl: Die Kamera zieht ihrem Ziel weich nach (Zoomen, Verschieben, Gartenwechsel),
//! zoomt auf den Mauszeiger zu und rüttelt kurz bei großen Momenten.
//!
//! Reine Rechnung ohne Grafikbibliothek, damit es sich prüfen lässt: `update` setzt am Ende
//! Ursprung und Zoom der Ansicht (`Iso`). Verschieben mit der Maus und die erste Ansicht kleben
//! (kein Nachziehen), alles andere fliegt.

use crate::iso::{self, Iso};

/// Wie stark die Kamera ihrem Ziel je Sekunde folgt.
const FOLLOW: f32 = 14.0;
/// Dauer eines Rüttelns in Sekunden.
pub const SHAKE_SECS: f32 = 0.34;
/// Stärke des Rüttelns in Pixeln.
const SHAKE_PX: f32 = 5.0;

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    /// Wohin die Kamera will (Eingabe, Ansicht einpassen, Zurücksetzen).
    target: (f32, f32),
    zoom_target: f32,
    /// Wo sie gerade steht; gezeigt wird dieser Stand, nicht das Ziel.
    at: (f32, f32),
    zoom: f32,
    /// Restzeit des Rüttelns.
    shake: f32,
    /// Wurde schon einmal eingepasst? Die erste Ansicht steht sofort, ab dann wird geflogen.
    started: bool,
}

impl Camera {
    pub fn new(origin: (f32, f32), zoom: f32) -> Self {
        Self { target: origin, zoom_target: zoom, at: origin, zoom, shake: 0.0, started: false }
    }

    /// Ein großer Moment (Level-Up, neue Rasse, Lieferung) rüttelt kurz an der Platte.
    pub fn shake(&mut self) {
        self.shake = SHAKE_SECS;
    }

    /// Ziel setzen; die Kamera zieht weich nach.
    pub fn drive_to(&mut self, origin: (f32, f32), zoom: f32) {
        self.target = origin;
        self.zoom_target = zoom;
    }

    /// Ziel setzen und sofort dort sein.
    pub fn jump_to(&mut self, origin: (f32, f32), zoom: f32) {
        self.drive_to(origin, zoom);
        self.at = origin;
        self.zoom = zoom;
    }

    /// Ansicht einpassen: beim ersten Mal sofort (sonst würde das Spiel mit einer Flugshow beginnen),
    /// bei jedem Gartenwechsel und beim Zurücksetzen weich.
    pub fn fit_to(&mut self, origin: (f32, f32), zoom: f32) {
        if self.started {
            self.drive_to(origin, zoom);
        } else {
            self.jump_to(origin, zoom);
            self.started = true;
        }
    }

    /// Verschieben per Tastendruck (weich nachziehend).
    pub fn pan_by(&mut self, delta: (f32, f32)) {
        self.drive_to((self.target.0 + delta.0, self.target.1 + delta.1), self.zoom_target);
    }

    /// Verschieben mit gedrückter Maus: die Platte klebt am Zeiger, ohne Nachziehen.
    pub fn drag_by(&mut self, delta: (f32, f32)) {
        self.jump_to((self.target.0 + delta.0, self.target.1 + delta.1), self.zoom_target);
    }

    /// Zoom auf einen Bildschirmpunkt: der Punkt unter dem Zeiger bleibt stehen.
    pub fn zoom_at(&mut self, screen: (f32, f32), factor: f32) {
        let next = iso::clamp_zoom(self.zoom_target * factor);
        let k = next / self.zoom_target;
        self.target = iso::scale_around(self.target, screen, k);
        self.zoom_target = next;
        // Der gezeigte Stand zoomt mit demselben Faktor, sonst würde es beim nächsten Bild springen.
        self.at = iso::scale_around(self.at, screen, k);
        self.zoom = iso::clamp_zoom(self.zoom * k);
    }

    /// Ein Bild: dem Ziel folgen (bei reduzierter Bewegung sofort) und das Rütteln abbauen.
    /// Setzt Ursprung und Zoom der Ansicht.
    pub fn update(&mut self, view: &mut Iso, reduced: bool, dt: f32, time: f32) {
        if reduced {
            self.at = self.target;
            self.zoom = self.zoom_target;
        } else {
            self.at = (
                iso::approach(self.at.0, self.target.0, FOLLOW, dt),
                iso::approach(self.at.1, self.target.1, FOLLOW, dt),
            );
            self.zoom = iso::approach(self.zoom, self.zoom_target, FOLLOW, dt);
        }
        let shake = if reduced || self.shake <= 0.0 {
            (0.0, 0.0)
        } else {
            self.shake = (self.shake - dt).max(0.0);
            let strength = SHAKE_PX * (self.shake / SHAKE_SECS);
            ((time * 61.0).sin() * strength, (time * 47.0).cos() * strength)
        };
        view.origin = (self.at.0 + shake.0, self.at.1 + shake.1);
        view.zoom = self.zoom;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        let mut cam = Camera::new((100.0, 50.0), 1.0);
        cam.jump_to((100.0, 50.0), 1.0);
        cam
    }

    fn view() -> Iso {
        Iso::new(80.0, 40.0, (0.0, 0.0), 1.0)
    }

    #[test]
    fn the_first_view_stands_still_and_later_views_fly() {
        let mut cam = Camera::new((0.0, 0.0), 1.0);
        cam.fit_to((10.0, 20.0), 0.8);
        assert_eq!(cam.at, (10.0, 20.0), "die erste Ansicht springt");
        cam.fit_to((300.0, 400.0), 1.4);
        cam.update(&mut view(), false, 1.0 / 60.0, 0.0);
        assert!(cam.at.0 > 10.0 && cam.at.0 < 300.0, "auf dem Weg: {}", cam.at.0);
        assert!(cam.zoom > 0.8 && cam.zoom < 1.4, "auch der Zoom fliegt: {}", cam.zoom);
    }

    #[test]
    fn reduced_motion_jumps_straight_to_the_target() {
        let mut cam = camera();
        let mut v = view();
        cam.drive_to((900.0, 500.0), 2.0);
        cam.update(&mut v, true, 0.016, 1.0);
        assert_eq!(v.origin, (900.0, 500.0));
        assert_eq!(v.zoom, 2.0);
    }

    #[test]
    fn the_camera_catches_up_with_its_target() {
        let mut cam = camera();
        let mut v = view();
        cam.drive_to((900.0, 500.0), 2.0);
        for _ in 0..120 {
            cam.update(&mut v, false, 1.0 / 60.0, 0.0);
        }
        assert!((v.origin.0 - 900.0).abs() < 0.5 && (v.origin.1 - 500.0).abs() < 0.5, "{:?}", v.origin);
        assert!((v.zoom - 2.0).abs() < 0.01, "{}", v.zoom);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let mut cam = camera();
        let mut v = view();
        cam.update(&mut v, true, 0.016, 0.0);
        let pointer = (400.0, 300.0);
        let before = v.from_screen_f(pointer.0, pointer.1);
        cam.zoom_at(pointer, 1.5);
        cam.update(&mut v, true, 0.016, 0.0);
        let after = v.from_screen_f(pointer.0, pointer.1);
        assert!((after.0 - before.0).abs() < 1e-3 && (after.1 - before.1).abs() < 1e-3, "{before:?} -> {after:?}");
        assert!(v.zoom > 1.0, "näher heran: {}", v.zoom);
    }

    #[test]
    fn the_zoom_stays_within_its_bounds() {
        let mut cam = camera();
        for _ in 0..40 {
            cam.zoom_at((400.0, 300.0), 1.5);
        }
        assert!(cam.zoom_target <= iso::MAX_ZOOM, "{}", cam.zoom_target);
        for _ in 0..80 {
            cam.zoom_at((400.0, 300.0), 1.0 / 1.5);
        }
        assert!(cam.zoom_target >= iso::MIN_ZOOM, "{}", cam.zoom_target);
    }

    #[test]
    fn dragging_sticks_to_the_pointer() {
        let mut cam = camera();
        let mut v = view();
        cam.drag_by((12.0, -4.0));
        cam.update(&mut v, false, 1.0 / 60.0, 0.0);
        assert_eq!(v.origin, (112.0, 46.0), "beim Ziehen darf nichts nachziehen");
    }

    #[test]
    fn the_shake_comes_and_goes_without_leaving_an_offset() {
        let mut cam = camera();
        let mut v = view();
        cam.shake();
        cam.update(&mut v, true, 0.016, 0.5);
        assert_eq!(v.origin, (100.0, 50.0), "reduzierte Bewegung rüttelt nicht");
        cam.update(&mut v, false, 0.016, 0.5);
        assert_ne!(v.origin, (100.0, 50.0), "es rüttelt");
        for _ in 0..60 {
            cam.update(&mut v, false, 0.016, 0.5);
        }
        assert!((v.origin.0 - 100.0).abs() < 0.5 && (v.origin.1 - 50.0).abs() < 0.5, "danach steht es wieder still: {:?}", v.origin);
    }
}
