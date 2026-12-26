//! Aussehen gezüchteter Sorten: Farben aus der gemeinsamen Palette des Kerns, Muster auf Blüten und Früchten, Größe
//! und die Schau-Merkmale (Duft, Nachtglanz, Schmetterlinge, Goldschimmer). Alles ist Schau, ohne Spielwirkung.

use farm_core::{Genome, Pattern, PALETTE};
use macroquad::prelude::*;

use super::draw::{proj, rgb, shade};
use super::draw_elements::{shadow, yaw_box};
use super::light;
use super::{Kind, Scene};
use super::theme::Rgb;
use crate::iso::Iso;

/// Farbe eines Paletten-Eintrags.
pub fn hue_rgb(hue: u8) -> Rgb {
    let (r, g, b, _) = PALETTE[usize::from(hue) % PALETTE.len()];
    (f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0)
}

/// Was eine Sorte an der Pflanze ändert.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub accent: Rgb,
    pub accent2: Rgb,
    pub pattern: Pattern,
    /// Faktor auf die Größe der Pflanze.
    pub scale: f32,
}

impl Look {
    pub fn of(g: &Genome) -> Self {
        Self { accent: hue_rgb(g.hue), accent2: hue_rgb(g.hue2), pattern: g.pattern, scale: g.size.scale() }
    }
}

/// Eine farbige Kugel (Blüte, Frucht, Rübe) mit dem Muster der Sorte; ohne Sorte einfarbig.
pub fn paint(x: f32, y: f32, r: f32, base: Rgb, look: Option<&Look>, seed: f32) {
    let Some(l) = look else {
        draw_circle(x, y, r, rgb(base, 1.0));
        return;
    };
    draw_circle(x, y, r, rgb(l.accent, 1.0));
    match l.pattern {
        Pattern::Plain => {}
        Pattern::Striped => {
            for k in [-0.45_f32, 0.0, 0.45] {
                let h = (1.0 - k * k).sqrt() * r * 0.9;
                draw_line(x + k * r - h * 0.25, y - h, x + k * r + h * 0.25, y + h, (r * 0.22).max(1.0), rgb(l.accent2, 1.0));
            }
        }
        Pattern::Speckled => {
            for i in 0..5 {
                let a = seed * 2.3 + i as f32 * 1.26;
                let d = r * (0.25 + 0.45 * ((i * 7 % 5) as f32 / 5.0));
                draw_circle(x + a.cos() * d, y + a.sin() * d, (r * 0.18).max(0.8), rgb(l.accent2, 1.0));
            }
        }
        Pattern::TwoTone => {
            draw_circle(x + r * 0.18, y + r * 0.18, r * 0.62, rgb(l.accent2, 1.0));
        }
    }
    draw_circle(x - r * 0.3, y - r * 0.32, r * 0.32, rgb(shade(l.accent, 1.25), 0.8));
}

/// Schau-Merkmale über dem Beet (Mitte des Beets in Gartenkoordinaten).
pub fn draw_effects(g: &Genome, iso: &Iso, x: f32, y: f32, time: f32, ripe: bool) {
    let s = iso.zoom * g.size.scale();
    let top = proj(iso, x, y, 14.0 * g.size.scale());
    if g.glow {
        let amount = light::glow_amount(light::current().night);
        if amount > 0.0 {
            // Stärke mindestens 0,3, sonst schluckt der Farbfilter das Licht
            light::push_glow(light::Glow { x: top.x, y: top.y, rx: 22.0 * s, ry: 15.0 * s, color: shade(hue_rgb(g.hue), 1.3), strength: (0.55 * amount).max(0.3) });
            draw_circle(top.x, top.y, 3.0 * s, rgb(shade(hue_rgb(g.hue), 1.5), 0.5 * amount));
        }
    }
    if g.scent && ripe {
        // helle Wölkchen, die langsam aufsteigen und vergehen
        for i in 0..4 {
            let t = (time * 0.25 + i as f32 * 0.25).fract();
            let p = proj(iso, x + (i as f32 * 1.7 + time * 0.3).sin() * 0.18, y + (i as f32 * 2.1).cos() * 0.18, 10.0 + 22.0 * t);
            draw_circle(p.x, p.y, (2.0 + 3.0 * t) * s, Color::new(0.97, 0.94, 1.0, 0.32 * (1.0 - t)));
        }
    }
    if g.butterflies {
        for i in 0..2 {
            let a = time * (0.9 + i as f32 * 0.25) + i as f32 * 3.1;
            let p = proj(iso, x + a.cos() * 0.42, y + (a * 1.3).sin() * 0.36, 16.0 + (a * 2.0).sin() * 4.0);
            let flap = (time * 14.0 + i as f32).sin().abs();
            let wing = hue_rgb(g.hue2);
            let (w, h) = (3.2 * s * (0.35 + 0.65 * flap), 2.6 * s);
            draw_ellipse(p.x - w * 0.6, p.y, w, h, 0.0, rgb(wing, 0.95));
            draw_ellipse(p.x + w * 0.6, p.y, w, h, 0.0, rgb(shade(wing, 0.85), 0.95));
            draw_line(p.x, p.y - h, p.x, p.y + h, 0.8 * s, rgb((0.15, 0.12, 0.1), 1.0));
        }
    }
    if g.gold {
        for i in 0..5 {
            let phase = (time * 1.7 + i as f32 * 0.9).sin();
            if phase > 0.55 {
                let p = proj(iso, x - 0.32 + (i as f32 * 0.37).fract() * 0.64, y - 0.3 + (i as f32 * 0.61).fract() * 0.6, 6.0 + i as f32 * 3.0);
                let r = (phase - 0.55) * 7.0 * s;
                draw_line(p.x - r, p.y, p.x + r, p.y, 1.2 * s, Color::new(1.0, 0.86, 0.35, 0.95));
                draw_line(p.x, p.y - r, p.x, p.y + r, 1.2 * s, Color::new(1.0, 0.86, 0.35, 0.95));
            }
        }
    }
}

/// Platz des Denkmals (ab Level 100): neben dem Bahnhof, in Gleisrichtung versetzt. (x, y, Ausrichtung im Bogenmaß)
pub fn monument_spot(scene: &Scene) -> Option<(f32, f32, f32)> {
    let station = scene.elements.iter().find(|e| e.kind == Kind::Station)?;
    let yaw = station.yaw.to_radians();
    let along = 0.8 * station.scale + 0.75;
    Some((station.x + yaw.cos() * along, station.y + yaw.sin() * along, yaw))
}

/// Denkmal der Lieblingssorte: Steinsockel mit Tafel, darauf die Pflanze in Gold gefasst.
pub fn draw_monument(scene: &Scene, base: &str, genome: &Genome, iso: &Iso, time: f32) {
    let Some((x, y, yaw)) = monument_spot(scene) else { return };
    shadow(iso, x, y, 0.62, 0.22);
    // Sockel so breit wie das Beet (0,92 Kacheln), damit die Pflanze sichtbar darauf steht
    yaw_box(iso, x, y, yaw, 1.08, 1.08, 0.0, 4.0, (0.62, 0.60, 0.56));
    yaw_box(iso, x, y, yaw, 0.96, 0.96, 4.0, 10.0, (0.74, 0.72, 0.68));
    yaw_box(iso, x, y, yaw, 1.0, 1.0, 14.0, 2.0, (0.86, 0.70, 0.30));
    // Pflanze auf dem Sockel: eigene Projektion, um die Sockelhöhe angehoben
    let lift = 16.0 * iso.zoom;
    let raised = Iso { origin: (iso.origin.0, iso.origin.1 - lift), ..*iso };
    let model = super::Model { id: base, kind: &farm_core::ItemKind::Plant, x, y, w: 1, h: 1, status: farm_core::PlotStatus::Ready, genome: Some(*genome) };
    super::draw_model(&model, &raised, time);
    // goldener Schimmer, damit es nach Auszeichnung aussieht
    let top = proj(iso, x, y, 30.0);
    let pulse = 0.5 + 0.5 * (time * 1.3).sin();
    draw_circle(top.x, top.y, 2.0 * iso.zoom, Color::new(1.0, 0.86, 0.35, 0.4 + 0.4 * pulse));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hue_has_a_distinct_colour() {
        let colours: Vec<String> = (0..farm_core::HUES).map(|h| format!("{:?}", hue_rgb(h))).collect();
        let mut unique = colours.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), colours.len());
    }

    #[test]
    fn the_look_follows_the_genome() {
        let g = Genome { hue: 6, hue2: 0, pattern: Pattern::Striped, size: farm_core::Size::Giant, scent: false, glow: false, butterflies: false, gold: false };
        let look = Look::of(&g);
        assert_eq!(look.accent, hue_rgb(6));
        assert_eq!(look.accent2, hue_rgb(0));
        assert!(look.scale > 1.4);
    }
}
