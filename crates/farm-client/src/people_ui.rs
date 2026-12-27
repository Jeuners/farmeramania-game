//! Bildschirm-Overlay für die Figuren: Sprechblasen über den Köpfen, Hover-Hervorhebung und Karte.

use farm_folk::agent::Agent;
use farm_folk::folk::Folk;
use macroquad::prelude::*;

use crate::iso::Iso;

const HOVER_RADIUS: f32 = 0.8;
const BUBBLE_LIFT: f32 = 46.0;
const CARD_BG: Color = Color::new(0.03, 0.06, 0.04, 0.92);
const CARD_EDGE: Color = Color::new(0.7, 0.8, 0.5, 0.9);

/// Welche Figur liegt unter dem Mauszeiger? Trifft den Körper (nicht nur den Fußpunkt) und nimmt die nächste.
pub fn agent_hit(folk: &Folk, iso: &Iso, mouse: (f32, f32)) -> Option<u32> {
    let z = iso.zoom.max(0.3);
    let mut best: Option<(f32, u32)> = None;
    for a in folk.agents().iter().filter(|a| a.is_visible()) {
        let (sx, sy) = iso.to_screen(a.pos.0, a.pos.1);
        let (cx, cy) = (sx, sy - 12.0 * z);
        let (dx, dy) = ((mouse.0 - cx).abs(), (mouse.1 - cy).abs());
        if dx <= 10.0 * z && dy <= 16.0 * z {
            let d = dx * dx + dy * dy;
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, a.id));
            }
        }
    }
    best.map(|(_, id)| id)
}

pub fn agent_under(folk: &Folk, iso: &Iso, mouse: (f32, f32)) -> Option<Agent> {
    let (gx, gy) = iso.from_screen_f(mouse.0, mouse.1);
    folk.agent_near((gx, gy), HOVER_RADIUS).cloned()
}

fn label(s: &str, x: f32, y: f32, size: f32, color: Color, font: Option<&Font>) {
    draw_text_ex(s, x, y, TextParams { font, font_size: size as u16, color, ..Default::default() });
}

/// Sprechblasen aller sichtbaren Figuren mit Text.
pub fn draw_bubbles(folk: &Folk, iso: &Iso, font: Option<&Font>, hide: Option<u32>) {
    let size = (13.0 * iso.zoom.clamp(0.9, 1.6)) as u16;
    for a in folk.agents().iter().filter(|a| a.is_visible()) {
        let Some(bubble) = a.bubble.as_ref().filter(|_| hide != Some(a.id)) else { continue };
        let (sx, sy) = iso.to_screen(a.pos.0, a.pos.1);
        let alpha = (bubble.left / 0.5).clamp(0.0, 1.0);
        let width = measure_text(&bubble.text, font, size, 1.0).width + 14.0;
        let height = size as f32 + 10.0;
        let (x, y) = (sx - width / 2.0, sy - (BUBBLE_LIFT * iso.zoom.clamp(0.8, 1.6)).max(34.0 * iso.zoom) - height);
        draw_rectangle(x, y, width, height, Color::new(1.0, 0.99, 0.94, 0.95 * alpha));
        draw_rectangle_lines(x, y, width, height, 1.2, Color::new(0.25, 0.2, 0.12, alpha));
        draw_triangle(vec2(sx - 4.0, y + height), vec2(sx + 4.0, y + height), vec2(sx, y + height + 6.0), Color::new(1.0, 0.99, 0.94, 0.95 * alpha));
        label(&bubble.text, x + 7.0, y + height - 6.0, size as f32, Color::new(0.1, 0.08, 0.05, alpha), font);
    }
}

/// Pulsierender Ring unter der Figur, mit der gerade gesprochen wird (man sieht, wer gemeint ist).
pub fn draw_talk_ring(agent: &Agent, iso: &Iso, time: f32) {
    let z = iso.zoom.max(0.8);
    let (sx, sy) = iso.to_screen(agent.pos.0, agent.pos.1);
    let pulse = 0.5 + 0.5 * (time * 3.0).sin();
    draw_ellipse(sx, sy + 1.0, (15.0 + 3.0 * pulse) * z, (7.5 + 1.5 * pulse) * z, 0.0, Color::new(1.0, 0.82, 0.3, 0.16 + 0.1 * pulse));
    draw_ellipse_lines(sx, sy + 1.0, (15.0 + 3.0 * pulse) * z, (7.5 + 1.5 * pulse) * z, 0.0, 2.0, Color::new(1.0, 0.86, 0.4, 0.55 + 0.4 * pulse));
}

/// Gedankenwolke über dem Kopf, solange die Figur überlegt: eine kleine Wolke mit drei hüpfenden Punkten
/// und zwei Bläschen, die zum Kopf führen. Sie wippt leicht auf und ab.
pub fn draw_thinking(agent: &Agent, iso: &Iso, time: f32) {
    let z = iso.zoom.clamp(0.8, 1.6) * 1.55;
    let (sx, sy) = iso.to_screen(agent.pos.0, agent.pos.1);
    let bob = (time * 2.2).sin() * 1.6 * z;
    let (cx, cy) = (sx + 6.0 * z, sy - 44.0 * z + bob);
    let fill = Color::new(1.0, 0.99, 0.95, 0.97);
    let edge = Color::new(0.25, 0.2, 0.12, 0.9);
    // Bläschen zum Kopf
    for (dx, dy, r) in [(-6.0, 14.0, 2.4), (-3.0, 22.0, 1.6)] {
        draw_circle(cx + dx * z, cy + dy * z, (r + 0.8) * z, edge);
        draw_circle(cx + dx * z, cy + dy * z, r * z, fill);
    }
    // Wolke: Umriss zuerst, dann die Füllung
    let puffs = [(-11.0, 1.0, 7.5), (-3.0, -4.0, 8.5), (7.0, -3.0, 8.0), (13.0, 2.0, 6.5), (1.0, 4.0, 8.0)];
    for (dx, dy, r) in puffs {
        draw_circle(cx + dx * z, cy + dy * z, (r + 1.1) * z, edge);
    }
    for (dx, dy, r) in puffs {
        draw_circle(cx + dx * z, cy + dy * z, r * z, fill);
    }
    for (i, dy) in crate::chat_style::dot_offsets(time).iter().enumerate() {
        draw_circle(cx + (-6.0 + i as f32 * 6.0) * z, cy + (2.0 + dy * 0.7) * z, 1.9 * z, Color::new(0.2, 0.16, 0.1, 1.0));
    }
}

/// Ring unter der Figur und Infokarte neben der Maus. Gibt `true` zurück, wenn eine Karte gezeigt wurde.
pub fn draw_hover(agent: &Agent, extra: Option<String>, iso: &Iso, mouse: (f32, f32), bounds: (f32, f32, f32, f32), font: Option<&Font>) {
    let (sx, sy) = iso.to_screen(agent.pos.0, agent.pos.1);
    draw_ellipse_lines(sx, sy, 16.0 * iso.zoom.max(0.8), 8.0 * iso.zoom.max(0.8), 0.0, 2.0, Color::new(1.0, 0.9, 0.4, 0.9));
    let mut lines = vec![agent.name.clone(), format!("{} – {}", agent.role.label(), agent.activity.label())];
    if !agent.persona.is_empty() {
        lines.push(agent.persona.clone());
    }
    if let Some(last) = agent.memory.last() {
        lines.push(format!("zuletzt: {last}"));
    }
    lines.extend(extra);
    let size = 18.0;
    let width = lines.iter().map(|l| measure_text(l, font, size as u16, 1.0).width).fold(0.0, f32::max) + 20.0;
    let height = lines.len() as f32 * 24.0 + 12.0;
    let (bx, by, bw, bh) = bounds;
    let x = (mouse.0 + 18.0).min(bx + bw - width - 4.0).max(bx + 4.0);
    let y = (mouse.1 + 18.0).min(by + bh - height - 4.0).max(by + 4.0);
    draw_rectangle(x, y, width, height, CARD_BG);
    draw_rectangle_lines(x, y, width, height, 1.5, CARD_EDGE);
    for (i, line) in lines.iter().enumerate() {
        let color = if i == 0 { Color::new(1.0, 0.85, 0.35, 1.0) } else { WHITE };
        label(line, x + 10.0, y + 24.0 + i as f32 * 24.0, size, color, font);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_folk::agent::Role;
    use farm_folk::track::Track;
    use farm_folk::world::{Place, PlaceKind, WorldSpec};

    fn folk() -> Folk {
        let track = Track::rounded_rect(1.0, 1.0, 19.0, 15.0, 1.5, 8);
        let mut f = Folk::new(4);
        f.set_world(WorldSpec {
            bounds: (0.0, 0.0, 20.0, 16.0),
            obstacles: vec![],
            rails: track.points().to_vec(),
            places: vec![Place { id: "platform".into(), kind: PlaceKind::Platform, pos: (6.0, 3.0), approach: (6.8, 3.8), note: String::new(), attention: false, name: String::new() }],
        });
        f.populate(&[Role::Farmer, Role::Child]);
        f
    }

    #[test]
    fn clicking_the_body_hits_and_clicking_far_away_does_not() {
        let f = folk();
        let iso = Iso::new(80.0, 40.0, (500.0, 100.0), 1.0);
        let a = &f.agents()[0];
        let (sx, sy) = iso.to_screen(a.pos.0, a.pos.1);
        assert_eq!(agent_hit(&f, &iso, (sx, sy - 12.0)), Some(a.id), "Körpermitte");
        assert_eq!(agent_hit(&f, &iso, (sx, sy - 22.0)), Some(a.id), "Kopf");
        assert_eq!(agent_hit(&f, &iso, (sx + 80.0, sy)), None);
        assert_eq!(agent_hit(&f, &iso, (sx, sy + 60.0)), None, "weit darunter");
    }

    #[test]
    fn hits_scale_with_the_zoom() {
        let f = folk();
        let a = &f.agents()[0];
        let near = Iso::new(80.0, 40.0, (500.0, 100.0), 3.0);
        let (sx, sy) = near.to_screen(a.pos.0, a.pos.1);
        assert_eq!(agent_hit(&f, &near, (sx + 20.0, sy - 36.0)), Some(a.id), "bei Zoom 3 ist die Figur größer");
        let far = Iso::new(80.0, 40.0, (500.0, 100.0), 1.0);
        let (fx, fy) = far.to_screen(a.pos.0, a.pos.1);
        assert_eq!(agent_hit(&f, &far, (fx + 20.0, fy - 36.0)), None);
    }
}
