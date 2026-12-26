//! Tageslicht: aus der Uhrzeit ergeben sich Farbstimmung, Belichtung, Schattenrichtung und -länge sowie
//! die Nachtstärke (Laternen und Fenster leuchten). Reine Rechnung; gezeichnet wird anderswo.

use std::cell::Cell;

use super::theme::Rgb;

/// Länge eines Spieltags in echten Sekunden.
pub const DAY_SECS: f64 = 720.0;
/// Uhrzeit beim Spielstart.
pub const START_HOUR: f32 = 9.0;
/// Tageszeit bei festem Tag: schräges, warmes Licht und lange weiche Schatten.
pub const FIXED_DAY_HOUR: f32 = 15.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub hour: f32,
    /// Farbstimmung des ganzen Bildes (Multiplikator je Kanal)
    pub tint: Rgb,
    pub exposure: f32,
    /// 0 = Tag, 1 = tiefe Nacht: Laternen und Fenster leuchten
    pub night: f32,
    /// Richtung, in die Schatten fallen (Gartenkoordinaten, Länge 1)
    pub shadow_dir: (f32, f32),
    /// Schattenlänge relativ zum Objektradius
    pub shadow_stretch: f32,
    /// Faktor auf die Schattenstärke (Nacht: schwacher Mondschatten)
    pub shadow_strength: f32,
    /// Feste Tageszeit statt Tageslauf (Anzeige „Tag“ statt der Uhrzeit)
    pub fixed: bool,
}

/// Stützpunkte des Tages: (Stunde, Stimmung, Belichtung, Nacht).
const KEYS: [(f32, Rgb, f32, f32); 10] = [
    (0.0, (0.50, 0.64, 1.00), 0.84, 1.0),
    (5.0, (0.62, 0.72, 1.00), 0.88, 0.9),
    (6.5, (1.12, 0.86, 0.72), 0.92, 0.35),
    (9.0, (1.04, 0.99, 0.93), 1.00, 0.0),
    (12.0, (1.00, 1.00, 0.98), 1.03, 0.0),
    (16.0, (1.05, 0.98, 0.90), 1.00, 0.0),
    (18.5, (1.16, 0.83, 0.62), 0.94, 0.25),
    (20.0, (0.86, 0.68, 0.84), 0.82, 0.7),
    (22.0, (0.52, 0.66, 1.00), 0.86, 1.0),
    (24.0, (0.50, 0.64, 1.00), 0.84, 1.0),
];

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Lighting {
    pub fn at(hour: f32) -> Self {
        let h = hour.rem_euclid(24.0);
        let i = KEYS.windows(2).position(|w| h >= w[0].0 && h <= w[1].0).unwrap_or(0);
        let (a, b) = (KEYS[i], KEYS[i + 1]);
        let t = smooth(((h - a.0) / (b.0 - a.0)).clamp(0.0, 1.0));
        let tint = (mix(a.1 .0, b.1 .0, t), mix(a.1 .1, b.1 .1, t), mix(a.1 .2, b.1 .2, t));
        let sun = if (6.0..=20.0).contains(&h) { (std::f32::consts::PI * (h - 6.0) / 14.0).sin().max(0.0) } else { 0.0 };
        let angle = (45.0 + (h.clamp(5.0, 20.0) - 12.0) / 7.0 * 70.0).to_radians();
        Self {
            hour: h,
            tint,
            exposure: mix(a.2, b.2, t),
            night: mix(a.3, b.3, t),
            shadow_dir: (angle.cos(), angle.sin()),
            shadow_stretch: if sun > 0.02 { 1.0 + 2.2 * (1.0 - sun) } else { 1.6 },
            shadow_strength: if sun > 0.02 { 0.6 + 0.4 * sun.sqrt() } else { 0.3 },
            fixed: false,
        }
    }

    /// Immer Tag: warmes Nachmittagslicht ohne Nacht (wenn der Tageslauf ausgeschaltet ist).
    pub fn fixed_day() -> Self {
        Self { fixed: true, ..Self::at(FIXED_DAY_HOUR) }
    }

    pub fn clock_label(&self) -> String {
        if self.fixed {
            return "Tag".to_string();
        }
        let minutes = (self.hour * 60.0).floor() as u32 % (24 * 60);
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

impl Default for Lighting {
    fn default() -> Self {
        Self::at(11.0)
    }
}

/// Spielstunde zur Zeit `secs` (Sekunden seit Programmstart); `frozen` hält die Uhr an (Screenshots, Tests).
pub fn game_hour(secs: f64, frozen: Option<f32>) -> f32 {
    frozen.unwrap_or_else(|| (f64::from(START_HOUR) + secs * 24.0 / DAY_SECS).rem_euclid(24.0) as f32)
}

thread_local! {
    static CURRENT: Cell<Lighting> = Cell::new(Lighting::default());
    static GLOWS: std::cell::RefCell<Vec<Glow>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Ein Licht in Bildschirmkoordinaten (weiche Ellipse); wird in die Lichtebene gezeichnet, die erst NACH dem Farbfilter
/// dazugemischt wird, damit warmes Licht auch bei blauer Nacht warm bleibt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    pub x: f32,
    pub y: f32,
    pub rx: f32,
    pub ry: f32,
    pub color: Rgb,
    pub strength: f32,
}

/// Mehr Lichter als das in einem Bild sind ein Fehler (z. B. Lichter, die nie abgeholt werden).
const MAX_GLOWS: usize = 4_000;

pub fn push_glow(glow: Glow) {
    if glow.strength <= 0.0 {
        return;
    }
    GLOWS.with(|g| {
        let mut list = g.borrow_mut();
        if list.len() < MAX_GLOWS {
            list.push(glow);
        }
    });
}

/// Holt alle Lichter dieses Bildes ab (und leert die Liste).
pub fn take_glows() -> Vec<Glow> {
    GLOWS.with(|g| std::mem::take(&mut *g.borrow_mut()))
}

/// Wie stark Lichter leuchten: erst in der Dämmerung, nachts voll.
pub fn glow_amount(night: f32) -> f32 {
    ((night - 0.08) / 0.6).clamp(0.0, 1.0)
}

pub fn set(light: Lighting) {
    CURRENT.with(|c| c.set(light));
}

pub fn current() -> Lighting {
    CURRENT.with(Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_wraps_around_and_stays_continuous() {
        let (a, b) = (Lighting::at(0.0), Lighting::at(24.0));
        assert_eq!(a.tint, b.tint);
        assert_eq!(Lighting::at(25.0).hour, 1.0);
        let mut prev = Lighting::at(0.0);
        for step in 1..=480 {
            let next = Lighting::at(step as f32 * 0.05);
            assert!((next.exposure - prev.exposure).abs() < 0.03, "Sprung der Belichtung bei {}", next.hour);
            assert!((next.night - prev.night).abs() < 0.06, "Sprung der Nacht bei {}", next.hour);
            prev = next;
        }
    }

    #[test]
    fn night_is_dark_and_lit_noon_is_bright() {
        let (night, noon) = (Lighting::at(1.0), Lighting::at(12.0));
        assert!(night.night > 0.9 && noon.night < 0.01);
        assert!(night.exposure < noon.exposure && night.exposure >= 0.6, "auch nachts noch spielbar hell");
        assert!(night.tint.2 > night.tint.0, "Nacht ist bläulich");
        assert!(Lighting::at(18.5).tint.0 > Lighting::at(18.5).tint.2, "Abend ist warm");
    }

    #[test]
    fn shadows_are_longest_at_the_edges_of_the_day_and_always_unit_direction() {
        let (noon, evening) = (Lighting::at(12.0), Lighting::at(18.5));
        assert!(evening.shadow_stretch > noon.shadow_stretch);
        assert!(noon.shadow_strength > Lighting::at(2.0).shadow_strength, "Mondschatten ist schwächer");
        for h in 0..48 {
            let (dx, dy) = Lighting::at(h as f32 * 0.5).shadow_dir;
            assert!((dx * dx + dy * dy - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn the_shadow_swings_over_the_day() {
        assert_ne!(Lighting::at(8.0).shadow_dir, Lighting::at(17.0).shadow_dir);
    }

    #[test]
    fn the_game_clock_runs_a_full_day_in_day_secs() {
        assert_eq!(game_hour(0.0, None), START_HOUR);
        assert!((game_hour(DAY_SECS, None) - START_HOUR).abs() < 1e-3);
        assert_eq!(game_hour(123.0, Some(20.0)), 20.0);
    }

    #[test]
    fn glows_are_collected_per_frame_and_taken_once() {
        let _ = take_glows();
        push_glow(Glow { x: 1.0, y: 2.0, rx: 10.0, ry: 5.0, color: (1.0, 0.8, 0.4), strength: 0.8 });
        push_glow(Glow { x: 3.0, y: 4.0, rx: 10.0, ry: 5.0, color: (1.0, 0.8, 0.4), strength: 0.0 });
        let taken = take_glows();
        assert_eq!(taken.len(), 1, "ein Licht ohne Stärke wird gar nicht erst gemerkt");
        assert!(take_glows().is_empty(), "danach ist die Liste leer");
    }

    #[test]
    fn the_glow_list_is_capped_so_it_cannot_grow_without_end() {
        let _ = take_glows();
        for _ in 0..(MAX_GLOWS + 500) {
            push_glow(Glow { x: 0.0, y: 0.0, rx: 1.0, ry: 1.0, color: (1.0, 1.0, 1.0), strength: 1.0 });
        }
        assert_eq!(take_glows().len(), MAX_GLOWS);
    }

    #[test]
    fn lights_stay_off_by_day_and_come_on_towards_the_evening() {
        assert_eq!(glow_amount(0.0), 0.0);
        assert_eq!(glow_amount(0.05), 0.0);
        assert!(glow_amount(0.35) > 0.2 && glow_amount(0.35) < 0.8);
        assert_eq!(glow_amount(1.0), 1.0);
        assert!(glow_amount(0.5) > glow_amount(0.3));
    }

    #[test]
    fn the_fixed_day_never_turns_dark_and_says_so() {
        let day = Lighting::fixed_day();
        assert!(day.fixed && day.night == 0.0 && day.exposure >= 0.95);
        assert_eq!(day.clock_label(), "Tag");
        assert!(!Lighting::at(12.0).fixed);
    }

    #[test]
    fn the_clock_label_is_two_digit() {
        assert_eq!(Lighting::at(7.25).clock_label(), "07:15");
        assert_eq!(Lighting::at(23.99).clock_label(), "23:59");
    }
}
