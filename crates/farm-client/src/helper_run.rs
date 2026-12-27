//! Der Helfer: eine Figur, die den offenen Frachtauftrag selbstständig erfüllt. Er plant nicht selbst,
//! sondern fragt `farm_core::next_step`, läuft zum Feld und führt dann ein normales Kommando aus.

use farm_folk::agent::{Activity, Agent, Gear, Hat, Look, Role, Task};
use farm_folk::Pt;

use super::*;

const WALK_SPEED: f32 = 2.6;
const WORK_SECS: f64 = 0.45;
const MAX_IDLE_SECS: u64 = 4;
const HELPER_ID: u32 = 9_000;

/// Zustand des Helfers (nicht Teil des Spielstands).
pub struct HelperRun {
    pub on: bool,
    pub note: String,
    pub agent: Agent,
    next_at: f64,
    /// Kommando, das nach dem Hingehen ausgeführt wird, und sein Ziel auf dem Feld.
    pending: Option<(Command, Option<Pt>)>,
    work_until: f64,
}

impl HelperRun {
    pub fn new() -> Self {
        let look = Look {
            skin: (0.93, 0.76, 0.62),
            hair: (0.35, 0.22, 0.12),
            hair_style: 0,
            shirt: (0.2, 0.55, 0.85),
            trousers: (0.3, 0.3, 0.4),
            hat: Hat::Cap,
            gear: Gear::Basket,
            height: 0.95,
            dress: false,
            beard: None,
        };
        let agent = Agent::new(HELPER_ID, "Helfer".into(), Role::Farmer, "fleißiger Helfer".into(), look, (10.5, 10.5));
        Self { on: false, note: "aus".into(), agent, next_at: 0.0, pending: None, work_until: 0.0 }
    }

    /// Gartenkachel eines Kommandos, falls es an einem Feld stattfindet.
    pub fn tile_of(command: &Command) -> Option<(u8, u8)> {
        match command {
            Command::Plant { x, y, .. } | Command::Harvest { x, y } | Command::Feed { x, y } | Command::Clean { x, y } | Command::Fertilize { x, y } | Command::Water { x, y } => Some((*x, *y)),
            _ => None,
        }
    }

    fn task_of(command: &Command) -> Task {
        match command {
            Command::Plant { .. } => Task::Hoe,
            Command::Harvest { .. } => Task::Harvest,
            Command::Feed { .. } => Task::Feed,
            Command::Water { .. } => Task::Water,
            _ => Task::Look,
        }
    }

    /// Schritt Richtung Ziel; `true`, wenn angekommen.
    fn walk(&mut self, to: Pt, dt: f32) -> bool {
        let (dx, dy) = (to.0 - self.agent.pos.0, to.1 - self.agent.pos.1);
        let dist = dx.hypot(dy);
        if dist < 0.08 {
            return true;
        }
        let step = (WALK_SPEED * dt).min(dist);
        self.agent.pos = (self.agent.pos.0 + dx / dist * step, self.agent.pos.1 + dy / dist * step);
        self.agent.heading = dy.atan2(dx);
        self.agent.walk_phase += dt * 9.0;
        self.agent.activity = Activity::Walking;
        false
    }
}

impl Game {
    pub(crate) fn toggle_helper(&mut self) {
        self.helper.on = !self.helper.on;
        self.helper.pending = None;
        self.helper.next_at = 0.0;
        self.helper.note = if self.helper.on { "bereit".into() } else { "aus".into() };
        self.helper.agent.activity = Activity::Idle;
        let text = if self.helper.on { "Helfer arbeitet für dich" } else { "Helfer pausiert" };
        self.say(text.into());
    }

    /// Einmal pro Bild: laufen, arbeiten oder den nächsten Schritt erfragen.
    pub(crate) fn tick_helper(&mut self, dt: f32) {
        if !self.helper.on {
            return;
        }
        let time = get_time();
        if let Some((_, target)) = self.helper.pending.clone() {
            let arrived = target.is_none_or(|t| self.helper.walk(t, dt));
            if !arrived {
                return;
            }
            if self.helper.work_until == 0.0 {
                self.helper.work_until = time + WORK_SECS;
                let task = self.helper.pending.as_ref().map_or(Task::Look, |(c, _)| HelperRun::task_of(c));
                self.helper.agent.activity = Activity::Working(task);
            }
            if time >= self.helper.work_until {
                if let Some((command, _)) = self.helper.pending.take() {
                    self.run_helper_command(command);
                }
                self.helper.work_until = 0.0;
                self.helper.agent.activity = Activity::Idle;
                self.helper.next_at = time + 0.25;
            }
            return;
        }
        if time < self.helper.next_at {
            return;
        }
        let step = farm_core::next_step(self.backend.state(), &self.catalog, self.now());
        self.helper.note = match &step.subject {
            Some(subject) if !subject.is_empty() => step.note.replace(subject.as_str(), &shop::display_name(subject)),
            _ => step.note.clone(),
        };
        match step.command {
            Some(command) => {
                let target = HelperRun::tile_of(&command).map(|(x, y)| (f32::from(x) + 0.5, f32::from(y) + 0.5));
                self.helper.pending = Some((command, target));
            }
            None => {
                self.helper.agent.activity = Activity::Idle;
                self.helper.next_at = time + step.retry_after_secs.min(MAX_IDLE_SECS) as f64;
            }
        }
    }

    fn run_helper_command(&mut self, command: Command) {
        let tile = HelperRun::tile_of(&command);
        let delivered = matches!(command, Command::FreightDeliver);
        let burst = match &command {
            Command::Harvest { .. } => Some(particles::Burst::Sparkle),
            Command::Plant { .. } => Some(particles::Burst::Dust),
            _ => None,
        };
        match self.backend.submit(self.now(), command) {
            Ok(events) => {
                if let (Some(kind), Some((x, y))) = (burst, tile) {
                    self.particles.burst(kind, f32::from(x) + 0.5, f32::from(y) + 0.5);
                }
                for event in &events {
                    if let Event::LevelUp { level } = event {
                        self.banner = Some((format!("LEVEL {level}!"), get_time()));
                    }
                }
                self.people.on_events(&events);
                if delivered {
                    self.say(events.iter().map(describe).collect::<Vec<_>>().join(" | "));
                }
            }
            Err(e) => {
                self.helper.note = e.to_string();
                self.helper.next_at = get_time() + 3.0;
            }
        }
        if let Some(e) = self.backend.take_persist_error() {
            self.say(format!("SPEICHERN FEHLGESCHLAGEN: {e}"));
        }
    }

    /// Statusschild über dem Helfer („pflanzt Spinat“).
    pub(crate) fn draw_helper_note(&self, font: Option<&Font>) {
        if !self.helper.on || self.helper.note.is_empty() {
            return;
        }
        let (x, y) = self.iso.to_screen(self.helper.agent.pos.0, self.helper.agent.pos.1);
        let label = shop::truncate(&self.helper.note, 34);
        let size = 15.0;
        let w = measure_text(&label, font, size as u16, 1.0).width + 18.0;
        let (bx, by) = (x - w / 2.0, y - 78.0 * self.iso.zoom.max(0.7));
        ui::rounded(bx, by, w, 24.0, 12.0, ui::rgba(ui::color::BG, 0.9));
        text(&label, bx + 9.0, by + 17.0, size, ui::rgba(ui::color::ACCENT, 1.0), font);
    }

    /// Der Helfer als Figur (nur wenn er arbeitet), zum Mitzeichnen mit den anderen Figuren.
    pub(crate) fn helper_figure(&self) -> Option<Agent> {
        self.helper.on.then(|| self.helper.agent.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_field_commands_have_a_tile() {
        assert_eq!(HelperRun::tile_of(&Command::Harvest { x: 3, y: 4 }), Some((3, 4)));
        assert_eq!(HelperRun::tile_of(&Command::Plant { item: "wheat".into(), x: 1, y: 2 }), Some((1, 2)));
        assert_eq!(HelperRun::tile_of(&Command::FreightDeliver), None);
        assert_eq!(HelperRun::tile_of(&Command::MillQueue { recipe: 1 }), None);
    }

    #[test]
    fn the_helper_walks_in_a_straight_line_and_stops_at_the_target() {
        let mut h = HelperRun::new();
        h.agent.pos = (0.0, 0.0);
        let mut arrived = false;
        for _ in 0..200 {
            if h.walk((3.0, 4.0), 0.05) {
                arrived = true;
                break;
            }
        }
        assert!(arrived);
        assert!((h.agent.pos.0 - 3.0).abs() < 0.1 && (h.agent.pos.1 - 4.0).abs() < 0.1);
        assert_eq!(h.agent.activity, Activity::Walking);
    }

    #[test]
    fn a_new_helper_is_off_and_idle() {
        let h = HelperRun::new();
        assert!(!h.on);
        assert_eq!(h.note, "aus");
    }
}
