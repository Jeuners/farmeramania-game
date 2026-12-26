//! Zug mit Halt am Bahnhof: fährt Runden, bremst vor dem Bahnsteig, wartet und fährt wieder an.

use crate::track::{Track, TrackPoint};

pub const CRUISE_SPEED: f32 = 1.3;
const DECEL: f32 = 0.9;
/// Haltezeit im Bahnhof in Sekunden.
pub const DWELL_SECS: f32 = 9.0;
const STOP_EPS: f32 = 0.04;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrainState {
    Running,
    /// Bremst; `eta` = Sekunden bis zum Halt
    Arriving { eta: f32 },
    Stopped { left: f32 },
    Departing,
}

#[derive(Debug, Clone)]
pub struct TrainSim {
    track: Track,
    /// Weglänge des Zuglängs-Mittelpunkts am Bahnsteig
    station_s: f32,
    /// Länge des Zuges insgesamt inkl. Abstände
    length: f32,
    /// Weglänge der Zugspitze (wächst unbegrenzt)
    head: f32,
    speed: f32,
    state: TrainState,
}

impl TrainSim {
    /// `station_s`: Weglänge am Bahnsteig; `car_lengths`: Länge der Wagen (Lok zuerst), `gap`: Abstand dazwischen.
    pub fn new(track: Track, station_s: f32, car_lengths: &[f32], gap: f32, start: f32) -> Self {
        let length = car_lengths.iter().sum::<f32>() + gap * car_lengths.len().saturating_sub(1) as f32;
        Self { track, station_s, length, head: start, speed: CRUISE_SPEED, state: TrainState::Running }
    }

    pub fn state(&self) -> TrainState {
        self.state
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Stelle der Zugspitze, an der der Zug hält (Zugmitte am Bahnsteig).
    fn stop_head(&self) -> f32 {
        self.station_s + self.length / 2.0
    }

    /// Weg bis zur Haltestelle (immer vorwärts, 0 ..< Streckenlänge).
    fn remaining(&self) -> f32 {
        (self.stop_head() - self.head).rem_euclid(self.track.length())
    }

    pub fn is_stopped(&self) -> bool {
        matches!(self.state, TrainState::Stopped { .. })
    }

    pub fn track(&self) -> &Track {
        &self.track
    }

    /// Zugspitze auf der Strecke.
    pub fn head_point(&self) -> TrackPoint {
        self.track.at(self.head)
    }

    /// Position der Wagenmitte für einen Wagen, der `offset` hinter der Spitze beginnt und `length` lang ist.
    pub fn car_point(&self, offset: f32, length: f32) -> TrackPoint {
        self.track.at(self.head - offset - length / 2.0)
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.min(0.25);
        match self.state {
            TrainState::Running | TrainState::Departing => {
                let braking_distance = self.speed * self.speed / (2.0 * DECEL);
                let remaining = self.remaining();
                if self.state == TrainState::Running && remaining <= braking_distance + 0.01 && remaining > STOP_EPS {
                    self.state = TrainState::Arriving { eta: 2.0 * remaining / self.speed.max(0.05) };
                } else {
                    if self.state == TrainState::Departing {
                        self.speed = (self.speed + DECEL * dt).min(CRUISE_SPEED);
                        // erst weit genug vom Bahnsteig weg wieder auf Fahrt umschalten
                        if self.speed >= CRUISE_SPEED - 1e-3 && remaining > braking_distance + 1.0 {
                            self.state = TrainState::Running;
                        }
                    }
                    self.head += self.speed * dt;
                }
            }
            TrainState::Arriving { .. } => {
                let remaining = self.remaining();
                // v = sqrt(2·a·s): gleichmäßiges Bremsen genau bis zur Haltemarke
                let target = (2.0 * DECEL * remaining.max(0.0)).sqrt().min(self.speed).max(0.04);
                self.speed = target;
                let step = self.speed * dt;
                if remaining <= step.max(STOP_EPS) {
                    self.head += remaining;
                    self.speed = 0.0;
                    self.state = TrainState::Stopped { left: DWELL_SECS };
                } else {
                    self.head += step;
                    self.state = TrainState::Arriving { eta: 2.0 * (remaining - step) / self.speed.max(0.05) };
                }
            }
            TrainState::Stopped { left } => {
                let left = left - dt;
                self.state = if left <= 0.0 { TrainState::Departing } else { TrainState::Stopped { left } };
            }
        }
    }

    /// Sekunden, bis der Zug den Bahnhof erreicht (0, wenn er dort steht; sonst grob geschätzt).
    pub fn eta_to_station(&self) -> f32 {
        match self.state {
            TrainState::Stopped { .. } => 0.0,
            TrainState::Arriving { eta } => eta,
            _ => self.remaining() / CRUISE_SPEED,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim() -> TrainSim {
        let track = Track::rounded_rect(0.0, 0.0, 20.0, 14.0, 1.5, 8);
        TrainSim::new(track, 6.0, &[0.95, 0.8, 0.8, 0.8], 0.14, 0.0)
    }

    fn run(sim: &mut TrainSim, seconds: f32) {
        let mut t = 0.0;
        while t < seconds {
            sim.update(0.05);
            t += 0.05;
        }
    }

    #[test]
    fn the_train_stops_exactly_at_the_platform() {
        let mut s = sim();
        let mut stopped_at = None;
        for _ in 0..4000 {
            s.update(0.05);
            if s.is_stopped() {
                stopped_at = Some(s.head);
                break;
            }
        }
        let head = stopped_at.expect("Zug hat nie gehalten");
        assert!((head - s.stop_head()).abs() < 0.1 || ((head - s.stop_head()).rem_euclid(s.track.length())).min(s.track.length() - (head - s.stop_head()).rem_euclid(s.track.length())) < 0.1);
        assert_eq!(s.speed(), 0.0);
    }

    #[test]
    fn it_waits_for_the_dwell_time_then_departs() {
        let mut s = sim();
        while !s.is_stopped() {
            s.update(0.05);
        }
        let before = s.head;
        run(&mut s, DWELL_SECS - 0.5);
        assert!(s.is_stopped(), "noch im Halt");
        assert_eq!(s.head, before, "steht still");
        run(&mut s, 1.0);
        assert!(!s.is_stopped());
        run(&mut s, 3.0);
        assert!(s.head > before + 1.0, "fährt wieder");
    }

    #[test]
    fn it_completes_laps_and_stops_again_each_time() {
        let mut s = sim();
        let mut stops = 0;
        let mut was_stopped = false;
        for _ in 0..40_000 {
            s.update(0.05);
            if s.is_stopped() && !was_stopped {
                stops += 1;
            }
            was_stopped = s.is_stopped();
            if stops == 3 {
                break;
            }
        }
        assert_eq!(stops, 3, "hält jede Runde");
    }

    #[test]
    fn speed_never_exceeds_cruise_and_is_never_negative() {
        let mut s = sim();
        for _ in 0..8000 {
            s.update(0.05);
            assert!((0.0..=CRUISE_SPEED + 1e-3).contains(&s.speed()), "{}", s.speed());
        }
    }

    #[test]
    fn braking_is_announced_with_a_shrinking_eta() {
        let mut s = sim();
        let mut last = f32::MAX;
        let mut seen = 0;
        for _ in 0..4000 {
            s.update(0.05);
            if let TrainState::Arriving { eta } = s.state() {
                assert!(eta <= last + 0.3, "eta wird kleiner: {eta} nach {last}");
                last = eta;
                seen += 1;
            }
            if s.is_stopped() {
                break;
            }
        }
        assert!(seen > 5);
        assert_eq!(s.eta_to_station(), 0.0);
    }

    #[test]
    fn car_positions_follow_the_head_along_the_track() {
        let s = sim();
        let head = s.head_point();
        let second = s.car_point(0.95 + 0.14, 0.8);
        let d = ((head.x - second.x).powi(2) + (head.y - second.y).powi(2)).sqrt();
        assert!(d > 0.8 && d < 1.8, "{d}");
    }
}
