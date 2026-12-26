//! Kleine Partikel bei Aktionen: Glitzern beim Ernten, Erdstaub beim Pflanzen, Tropfen beim Gießen.
//! Die Bewegung ist reine Rechnung (testbar); gezeichnet wird mit einfachen Kreisen.

use farm_folk::rng::Rng;
use macroquad::prelude::*;

use crate::iso::Iso;
use crate::scene::project_point;

const GRAVITY: f32 = 60.0;
const MAX_PARTICLES: usize = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Burst {
    /// goldenes Glitzern (Ernte)
    Sparkle,
    /// braune Erdkrümel (Pflanzen, Ausmisten)
    Dust,
    /// blaue Tropfen (Gießen)
    Droplets,
    /// grüne Körnchen (Düngen)
    Leaves,
}

impl Burst {
    fn color(self) -> (f32, f32, f32) {
        match self {
            Burst::Sparkle => (1.0, 0.86, 0.35),
            Burst::Dust => (0.55, 0.40, 0.26),
            Burst::Droplets => (0.45, 0.72, 1.0),
            Burst::Leaves => (0.5, 0.85, 0.35),
        }
    }

    fn count(self) -> usize {
        match self {
            Burst::Sparkle => 16,
            Burst::Dust => 10,
            Burst::Droplets => 12,
            Burst::Leaves => 10,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub pos: (f32, f32),
    pub z: f32,
    pub vel: (f32, f32),
    pub vz: f32,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub color: (f32, f32, f32),
    pub glow: bool,
}

pub struct Particles {
    items: Vec<Particle>,
    rng: Rng,
}

impl Particles {
    pub fn new() -> Self {
        Self { items: Vec::new(), rng: Rng::new(0xFA2E) }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Neue Partikel am Gartenpunkt (x, y).
    pub fn burst(&mut self, kind: Burst, x: f32, y: f32) {
        for _ in 0..kind.count() {
            if self.items.len() >= MAX_PARTICLES {
                return;
            }
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let speed = self.rng.range(0.25, 1.0);
            let up = match kind {
                Burst::Sparkle => self.rng.range(18.0, 38.0),
                Burst::Droplets => self.rng.range(6.0, 18.0),
                _ => self.rng.range(10.0, 24.0),
            };
            let life = self.rng.range(0.55, 1.1);
            self.items.push(Particle {
                pos: (x, y),
                z: self.rng.range(2.0, 8.0),
                vel: (angle.cos() * speed, angle.sin() * speed),
                vz: up,
                life,
                max_life: life,
                size: self.rng.range(0.9, 1.9),
                color: kind.color(),
                glow: kind == Burst::Sparkle,
            });
        }
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.items {
            p.life -= dt;
            p.pos = (p.pos.0 + p.vel.0 * dt, p.pos.1 + p.vel.1 * dt);
            p.vz -= GRAVITY * dt;
            p.z = (p.z + p.vz * dt).max(0.0);
            if p.z == 0.0 {
                p.vel = (p.vel.0 * 0.6, p.vel.1 * 0.6);
                p.vz = 0.0;
            }
        }
        self.items.retain(|p| p.life > 0.0);
    }

    pub fn draw(&self, iso: &Iso) {
        for p in &self.items {
            let at = project_point(iso, p.pos.0, p.pos.1, p.z);
            let fade = (p.life / p.max_life).clamp(0.0, 1.0);
            let s = p.size * iso.zoom;
            if p.glow {
                draw_circle(at.x, at.y, s * 3.2, Color::new(p.color.0, p.color.1, p.color.2, 0.14 * fade));
            }
            draw_circle(at.x, at.y, s, Color::new(p.color.0, p.color.1, p.color.2, fade));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_creates_particles_that_all_die_out() {
        let mut p = Particles::new();
        p.burst(Burst::Sparkle, 3.0, 4.0);
        assert_eq!(p.len(), Burst::Sparkle.count());
        for _ in 0..400 {
            p.update(1.0 / 60.0);
        }
        assert_eq!(p.len(), 0, "nach gut 6 s ist alles verschwunden");
    }

    #[test]
    fn particles_fall_back_to_the_ground_and_never_sink_below_it() {
        let mut p = Particles::new();
        p.burst(Burst::Droplets, 0.0, 0.0);
        for _ in 0..30 {
            p.update(1.0 / 60.0);
            assert!(p.items.iter().all(|q| q.z >= 0.0));
        }
    }

    #[test]
    fn the_particle_count_is_capped() {
        let mut p = Particles::new();
        for _ in 0..200 {
            p.burst(Burst::Dust, 1.0, 1.0);
        }
        assert!(p.len() <= MAX_PARTICLES);
    }

    #[test]
    fn bursts_are_reproducible() {
        let (mut a, mut b) = (Particles::new(), Particles::new());
        a.burst(Burst::Leaves, 2.0, 2.0);
        b.burst(Burst::Leaves, 2.0, 2.0);
        assert_eq!(a.items, b.items);
    }
}
