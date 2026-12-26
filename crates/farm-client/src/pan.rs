//! Karte verschieben mit gedrückter rechter Maustaste. Ein Klick ohne nennenswerte Bewegung bleibt ein Klick
//! (Objekt entfernen); erst ab `THRESHOLD` Pixeln Weg wird daraus ein Verschieben.

/// Weg in Pixeln, ab dem aus einem Klick ein Ziehen wird.
pub const THRESHOLD: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanDrag {
    start: (f32, f32),
    last: (f32, f32),
    moved: bool,
}

/// Ergebnis beim Loslassen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Release {
    /// War nur ein Klick an dieser Stelle
    Click((f32, f32)),
    /// War ein Verschieben
    Dragged,
}

impl PanDrag {
    pub fn begin(at: (f32, f32)) -> Self {
        Self { start: at, last: at, moved: false }
    }

    /// Neue Mausposition: liefert, um wie viel die Karte jetzt verschoben werden soll.
    pub fn update(&mut self, at: (f32, f32)) -> (f32, f32) {
        let travelled = ((at.0 - self.start.0).powi(2) + (at.1 - self.start.1).powi(2)).sqrt();
        if !self.moved && travelled < THRESHOLD {
            return (0.0, 0.0);
        }
        // Beim Überschreiten der Schwelle rückwirkend ab dem Start verschieben, damit nichts „springt“
        let from = if self.moved { self.last } else { self.start };
        self.moved = true;
        self.last = at;
        (at.0 - from.0, at.1 - from.1)
    }

    pub fn finish(self) -> Release {
        if self.moved { Release::Dragged } else { Release::Click(self.start) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_wobble_stays_a_click() {
        let mut d = PanDrag::begin((100.0, 100.0));
        assert_eq!(d.update((102.0, 101.0)), (0.0, 0.0));
        assert_eq!(d.update((103.0, 98.0)), (0.0, 0.0));
        assert_eq!(d.finish(), Release::Click((100.0, 100.0)));
    }

    #[test]
    fn crossing_the_threshold_moves_the_map_by_the_whole_distance_so_far() {
        let mut d = PanDrag::begin((100.0, 100.0));
        assert_eq!(d.update((110.0, 100.0)), (10.0, 0.0), "kein Ruck beim Start");
        assert_eq!(d.update((115.0, 98.0)), (5.0, -2.0));
        assert_eq!(d.finish(), Release::Dragged);
    }

    #[test]
    fn going_back_to_the_start_after_dragging_is_still_a_drag() {
        let mut d = PanDrag::begin((50.0, 50.0));
        d.update((80.0, 50.0));
        d.update((50.0, 50.0));
        assert_eq!(d.finish(), Release::Dragged, "sonst würde beim Loslassen etwas entfernt");
    }

    #[test]
    fn total_movement_equals_the_pointer_travel() {
        let mut d = PanDrag::begin((0.0, 0.0));
        let mut sum = (0.0, 0.0);
        for p in [(2.0, 1.0), (9.0, 3.0), (14.0, 3.0), (30.0, -4.0)] {
            let (dx, dy) = d.update(p);
            sum = (sum.0 + dx, sum.1 + dy);
        }
        assert_eq!(sum, (30.0, -4.0));
    }
}
