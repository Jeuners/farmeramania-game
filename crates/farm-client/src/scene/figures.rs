//! Die kleinen Leute im Stil von Modelleisenbahn-Figuren: Körper mit Kopf, Gesicht, Haaren, Hut, Kleidung,
//! Zubehör und Bewegungen (Gehen, Ernten, Füttern, Gießen, Hacken, Winken, Sitzen). Alles aus Formen, dreht mit.

use farm_folk::agent::{Activity, Agent, Deposit, Gear, Hat, Rgb, Task};
use farm_folk::Pt;
use macroquad::prelude::*;

use super::draw::{polygon, proj, quad, rgb, shade};
use super::draw_elements::{shadow, yaw_box};
use crate::iso::Iso;

/// Körperhöhe eines Erwachsenen in Pixeln bei Zoom 1 (etwas größer als maßstäblich, damit man sie sieht).
const HEIGHT: f32 = 22.0;

/// Ein Punkt im Raum der Figur: vorn (f), seitlich (s) in Kacheln, oben (z) in Pixeln.
struct Body<'a> {
    iso: &'a Iso,
    x: f32,
    y: f32,
    yaw: f32,
    k: f32,
    /// Sprunghöhe
    lift: f32,
}

impl Body<'_> {
    fn p(&self, f: f32, s: f32, z: f32) -> Vec2 {
        let (c, sn) = (self.yaw.cos(), self.yaw.sin());
        proj(self.iso, self.x + f * c - s * sn, self.y + f * sn + s * c, (z + self.lift) * self.k)
    }

    fn ground(&self, f: f32, s: f32) -> (f32, f32) {
        let (c, sn) = (self.yaw.cos(), self.yaw.sin());
        (self.x + f * c - s * sn, self.y + f * sn + s * c)
    }

    fn px(&self, v: f32) -> f32 {
        v * self.k * self.iso.zoom
    }

    fn limb(&self, a: Vec2, b: Vec2, thick: f32, color: Rgb) {
        draw_line(a.x, a.y, b.x, b.y, self.px(thick), rgb(color, 1.0));
        draw_circle(b.x, b.y, self.px(thick) * 0.5, rgb(color, 1.0));
    }

    fn ball(&self, p: Vec2, r: f32, color: Rgb) {
        let r = self.px(r);
        draw_circle(p.x + r * 0.12, p.y + r * 0.16, r, rgb(shade(color, 0.72), 1.0));
        draw_circle(p.x, p.y, r * 0.94, rgb(color, 1.0));
        draw_circle(p.x - r * 0.28, p.y - r * 0.3, r * 0.45, rgb(shade(color, 1.2), 1.0));
    }
}

/// Kegelstumpf (Rock, Eimer, Hutkrone): Ringe um (cx, cy) bei zwei Höhen, Seitenflächen von hinten nach vorn.
#[allow(clippy::too_many_arguments)]
fn frustum(b: &Body, cx: f32, cy: f32, r_top: f32, z_top: f32, r_bottom: f32, z_bottom: f32, color: Rgb) {
    const SEGMENTS: usize = 10;
    let ring = |r: f32, z: f32, i: usize| {
        let a = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        proj(b.iso, cx + a.cos() * r, cy + a.sin() * r, z * b.k)
    };
    let center = proj(b.iso, cx, cy, 0.0);
    let mut faces: Vec<(f32, [Vec2; 4], f32)> = (0..SEGMENTS)
        .map(|i| {
            let quad_pts = [ring(r_bottom, z_bottom, i), ring(r_bottom, z_bottom, i + 1), ring(r_top, z_top, i + 1), ring(r_top, z_top, i)];
            let mid = (quad_pts[0] + quad_pts[1]) / 2.0;
            let light = if mid.x < center.x { 0.8 } else { 0.95 };
            (mid.y, quad_pts, light)
        })
        .collect();
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, q, light) in faces {
        quad(q[0], q[1], q[2], q[3], rgb(shade(color, light), 1.0));
    }
    let top: Vec<Vec2> = (0..SEGMENTS).map(|i| ring(r_top, z_top, i)).collect();
    polygon(&top, rgb(shade(color, 1.12), 1.0));
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Gelenkstellungen für diesen Augenblick: vorn/seitlich/oben je Hand und Fuß.
struct Rig {
    foot_l: (f32, f32),
    foot_r: (f32, f32),
    hand_l: (f32, f32, f32),
    hand_r: (f32, f32, f32),
    /// wie weit Schultern und Kopf nach vorn geneigt sind
    lean: f32,
    /// Höhe der Hüfte (sitzend niedriger)
    hip_z: f32,
    /// Blickdrehung des Kopfes relativ zum Körper
    head_yaw: f32,
    /// zusätzliche Kopfhöhe (Nicken, Atmen)
    bob: f32,
    sitting: bool,
    /// Werkzeug in der Hand: Spitze relativ zur rechten Hand
    tool: Option<(f32, f32)>,
    lift: f32,
}

fn rig(a: &Agent, time: f32) -> Rig {
    let seed = a.id as f32 * 1.7;
    let mut r = Rig {
        foot_l: (0.0, 0.0),
        foot_r: (0.0, 0.0),
        hand_l: (0.0, 0.055, 5.0),
        hand_r: (0.0, -0.055, 5.0),
        lean: 0.0,
        hip_z: 6.5,
        head_yaw: (time * 0.6 + seed).sin() * 0.5,
        bob: (time * 2.0 + seed).sin() * 0.15,
        sitting: false,
        tool: None,
        lift: 0.0,
    };
    match a.activity {
        Activity::Walking => {
            let phase = a.walk_phase;
            let swing = 0.075 * (a.look.height.max(0.7) / 0.95).min(1.1);
            r.foot_l = (phase.sin() * swing, (-phase.cos()).max(0.0) * 1.3);
            r.foot_r = (-phase.sin() * swing, (phase.cos()).max(0.0) * 1.3);
            r.hand_l = (-phase.sin() * 0.05, 0.055, 5.2);
            r.hand_r = (phase.sin() * 0.05, -0.055, 5.2);
            r.bob = phase.sin().abs() * 0.5;
            r.head_yaw = 0.0;
            r.lean = 0.012;
        }
        Activity::Working(task) => {
            let psi = time * 2.4 + seed;
            match task {
                Task::Harvest => {
                    let down = smooth((psi.sin() + 1.0) / 2.0);
                    r.lean = 0.07;
                    r.hand_r = (0.04 + 0.12 * down, -0.04, 7.5 - 6.0 * down);
                    r.hand_l = (0.03 + 0.1 * (1.0 - down), 0.04, 6.0 - 4.0 * (1.0 - down));
                    r.hip_z = 6.0;
                }
                Task::Feed => {
                    let t = (psi * 0.9).sin();
                    r.hand_r = (0.07 + 0.09 * t.max(0.0), -0.05, 9.5 + 1.5 * t);
                    r.hand_l = (0.05, 0.05, 7.0);
                    r.lean = 0.02;
                }
                Task::Water => {
                    r.hand_r = (0.12, -0.03, 6.8);
                    r.hand_l = (0.11, 0.04, 6.4);
                    r.lean = 0.045;
                }
                Task::Hoe => {
                    let cycle = ((time * 1.6 + seed) % 1.0).abs();
                    let raise = smooth(cycle / 0.55);
                    let strike = smooth((cycle - 0.55) / 0.2);
                    let up = if cycle < 0.55 { raise } else { 1.0 - strike };
                    r.hand_r = (-0.03 + 0.17 * (1.0 - up), -0.045, 4.0 + 12.0 * up);
                    r.hand_l = (-0.01 + 0.15 * (1.0 - up), 0.045, 3.0 + 9.0 * up);
                    r.lean = 0.02 + 0.06 * (1.0 - up);
                    r.tool = Some((0.2 - 0.08 * up, -9.0 * (1.0 - up)));
                }
                Task::Brush => {
                    r.hand_r = (0.12 + 0.05 * (psi * 3.0).sin(), -0.04, 7.0);
                    r.hand_l = (0.07, 0.05, 6.0);
                    r.lean = 0.04;
                }
                Task::Wave => {
                    r.hand_r = (0.02, -0.07 + 0.045 * (time * 7.0 + seed).sin(), 17.5);
                    r.head_yaw = 0.0;
                }
                Task::Rummage => {
                    // tief in die Tonne greifen, abwechselnd mit beiden Händen
                    let dig = (time * 7.0 + seed).sin();
                    r.lean = 0.055;
                    r.hand_r = (0.18, -0.04, 11.0 + 1.8 * dig);
                    r.hand_l = (0.18, 0.04, 11.0 - 1.8 * dig);
                    r.head_yaw = 0.0;
                }
                Task::Cheer => {
                    let hop = (time * 7.5).sin().abs();
                    r.lift = 4.5 * hop;
                    r.hand_r = (0.03, -0.075, 21.0);
                    r.hand_l = (0.02, 0.09, 6.5 + 1.5 * hop);
                    r.head_yaw = 0.0;
                }
                Task::Look => {
                    r.hand_r = (0.06, -0.02, 15.0);
                    r.bob = 0.4;
                }
            }
        }
        Activity::Sitting => {
            r.sitting = true;
            r.hip_z = 3.2;
            r.foot_l = (0.13, 0.0);
            r.foot_r = (0.13, 0.0);
            r.hand_l = (0.06, 0.045, 5.5);
            r.hand_r = (0.06, -0.045, 5.5);
        }
        Activity::Talking => {
            let g = (time * 3.0 + seed).sin();
            r.hand_r = (0.08, -0.07, 8.5 + 1.8 * g);
            r.hand_l = (0.05, 0.06, 6.0 + 0.6 * (time * 2.2).cos());
            r.bob = 0.3 * (time * 3.5 + seed).sin();
            r.head_yaw = 0.0;
        }
        Activity::Idle | Activity::Hidden => {}
    }
    r
}

pub fn draw_figure(a: &Agent, iso: &Iso, time: f32) {
    if !a.is_visible() {
        return;
    }
    let look = &a.look;
    let k = HEIGHT / 24.0 * look.height * 1.5 / 1.0; // 24 = Einheit der Maße unten
    let r = rig(a, time);
    // Beim Jubeln schaut die Figur zum Betrachter
    let yaw = if a.activity == Activity::Working(Task::Cheer) { std::f32::consts::FRAC_PI_4 - iso.angle } else { a.heading };
    let b = Body { iso, x: a.pos.0, y: a.pos.1, yaw, k: k * (1.0 / 1.5), lift: r.lift };
    shadow(iso, a.pos.0, a.pos.1, 0.13 * look.height, 0.22);

    let hip = r.hip_z;
    let shoulder_z = hip + 7.0 + r.bob * 0.4;
    let head_z = shoulder_z + 3.6 + r.bob;
    let lean_f = r.lean;
    let skin = look.skin;
    let shoe = (0.2, 0.14, 0.1);

    // Beine
    let hips = [(0.0, 0.034), (0.0, -0.034)];
    let feet = [r.foot_l, r.foot_r];
    if look.dress && !r.sitting {
        // Kleid: Beine nur kurz sichtbar unter dem Rock
    }
    for (i, (hf, hs)) in hips.iter().enumerate() {
        let hip_p = b.p(*hf, *hs, hip);
        let (ff, fz) = feet[i];
        let foot_p = if r.sitting { b.p(ff, *hs, 0.0) } else { b.p(ff, *hs, fz) };
        if r.sitting {
            let knee = b.p(ff, *hs, hip);
            b.limb(hip_p, knee, 2.2, look.trousers);
            b.limb(knee, foot_p, 2.0, look.trousers);
        } else {
            b.limb(hip_p, foot_p, 2.2, if look.dress { skin } else { look.trousers });
        }
        b.ball(foot_p + vec2(0.0, 0.2 * b.px(1.0)), 1.3, shoe);
    }

    // Arme hinter dem Körper zuerst
    let torso_mid = b.p(lean_f * 0.5, 0.0, (hip + shoulder_z) / 2.0);
    let arms = [(0.07_f32, r.hand_l), (-0.07, r.hand_r)];
    let arm_points: Vec<(Vec2, Vec2)> = arms.iter().map(|(s, h)| (b.p(lean_f, *s, shoulder_z - 0.6), b.p(h.0, h.1, h.2))).collect();
    let draw_arm = |i: usize| {
        let (sh, hand) = arm_points[i];
        b.limb(sh, hand, 1.9, look.shirt);
        b.ball(hand, 1.15, skin);
    };
    let (far, near): (Vec<usize>, Vec<usize>) = (0..2).partition(|&i| arm_points[i].1.y < torso_mid.y);
    for i in &far {
        draw_arm(*i);
    }
    // Werkzeug (Hacke): zwischen den Händen
    if let Some((reach, drop)) = r.tool {
        let hand = arm_points[1].1;
        let tip = b.p(reach, -0.04, 1.0 + drop.abs() * 0.0);
        draw_line(hand.x, hand.y, tip.x, tip.y, b.px(1.1), rgb((0.55, 0.38, 0.22), 1.0));
        draw_circle(tip.x, tip.y, b.px(1.7), rgb((0.62, 0.62, 0.66), 1.0));
    }

    // Rock oder Rumpf
    let (gx, gy) = b.ground(lean_f * 0.35, 0.0);
    if look.dress {
        frustum(&b, gx, gy, 0.045, hip + 5.0, 0.085, (hip - 2.8).max(2.0), shade(look.trousers, 1.15));
        yaw_box(iso, gx, gy, a.heading, 0.075, 0.11, hip + 1.5, 6.0 * b.k / 1.0, look.shirt);
    } else {
        yaw_box(iso, gx, gy, yaw, 0.08, 0.115, hip - 0.5 + r.lift, (shoulder_z - hip + 0.5) / 1.0, look.shirt);
        // Gürtel
        yaw_box(iso, gx, gy, yaw, 0.082, 0.118, hip - 0.4 + r.lift, 1.0, shade(look.trousers, 0.8));
    }
    if look.trousers == (0.26, 0.34, 0.50) && !look.dress {
        // Latzhose: dunkles Lätzchen
        yaw_box(iso, gx, gy, a.heading, 0.085, 0.07, hip + 1.2, 4.0, look.trousers);
    }

    // Kopf
    let head = b.p(lean_f * 1.4, 0.0, head_z);
    let head_r = 2.7;
    let facing_viewer = {
        let front = b.p(lean_f * 1.4 + 0.05, 0.0, head_z);
        front.y > head.y + 0.2
    };
    let hair = look.hair;
    let back_hair = |extra: f32| {
        let p = b.p(lean_f * 1.4 - 0.025, 0.0, head_z + 0.5 + extra);
        b.ball(p, head_r * 1.08, hair);
    };
    if facing_viewer && look.hair_style != 3 {
        back_hair(0.2);
    }
    b.ball(head, head_r, skin);
    if look.hair_style != 3 {
        if facing_viewer {
            // Pony: Haarkappe oben auf dem Kopf
            let top = b.p(lean_f * 1.4 + 0.004, 0.0, head_z + head_r * 0.78);
            let r = b.px(head_r * 0.86);
            draw_circle(top.x, top.y + r * 0.1, r, rgb(hair, 1.0));
            draw_circle(top.x - r * 0.25, top.y - r * 0.2, r * 0.5, rgb(shade(hair, 1.2), 1.0));
        } else {
            back_hair(0.25);
        }
        if look.hair_style == 2 {
            let tail_top = b.p(lean_f * 1.4 - 0.05, 0.0, head_z - 0.6);
            let tail_end = b.p(-0.06 - 0.01 * (time * 3.0).sin(), 0.0, head_z - 6.0);
            b.limb(tail_top, tail_end, 1.8, hair);
        }
    }
    // Gesicht: Augen und Nase zeigen die Blickrichtung (Kopf kann sich leicht drehen)
    let (hc, hs) = (r.head_yaw.cos(), r.head_yaw.sin());
    let face = |f: f32, s: f32| b.p(lean_f * 1.4 + f * hc - s * hs, f * hs + s * hc, head_z + 0.3);
    let front = face(0.05, 0.0);
    if front.y > head.y - 0.1 {
        if let Some(beard) = look.beard {
            let chin = b.p(lean_f * 1.4 + 0.02 * hc, 0.02 * hs, head_z - head_r * 0.42);
            draw_ellipse(chin.x, chin.y, b.px(head_r * 0.80), b.px(head_r * 0.56), 0.0, rgb(beard, 0.92));
            let mouth = face(0.05, 0.0);
            draw_ellipse(mouth.x, mouth.y + b.px(1.55), b.px(0.95), b.px(0.34), 0.0, rgb((0.74, 0.44, 0.38), 1.0));
        }
        for side in [0.022_f32, -0.022] {
            let eye = face(0.046, side);
            draw_circle(eye.x, eye.y, b.px(0.5), Color::new(0.1, 0.08, 0.08, 1.0));
        }
        let nose = face(0.058, 0.0);
        draw_circle(nose.x, nose.y + b.px(0.4), b.px(0.55), rgb(shade(skin, 0.86), 1.0));
    }
    draw_hat(&b, look.hat, head, head_z, lean_f * 1.4, head_r, look.shirt, facing_viewer);

    // Arme vor dem Körper
    for i in &near {
        draw_arm(*i);
    }
    draw_gear(&b, look.gear, &arm_points, &r, time);
    if let Some(what) = a.holding {
        draw_deposit(&b, what, arm_points[1].1, time);
    }
}

/// Der Fund in der hochgereckten Hand, mit Funkeln drumherum.
fn draw_deposit(b: &Body, what: Deposit, hand: Vec2, time: f32) {
    let u = b.px(1.0);
    match what {
        Deposit::Bottle => {
            let glass = (0.34, 0.68, 0.44);
            draw_rectangle(hand.x - 1.5 * u, hand.y - 7.0 * u, 3.0 * u, 6.2 * u, rgb(glass, 1.0));
            draw_rectangle(hand.x - 0.7 * u, hand.y - 9.6 * u, 1.4 * u, 2.8 * u, rgb(shade(glass, 0.9), 1.0));
            draw_rectangle(hand.x - 1.5 * u, hand.y - 5.0 * u, 3.0 * u, 2.0 * u, rgb((0.96, 0.94, 0.86), 1.0));
            draw_rectangle(hand.x - 1.1 * u, hand.y - 6.8 * u, 0.6 * u, 5.6 * u, Color::new(1.0, 1.0, 1.0, 0.5));
        }
        Deposit::Can => {
            draw_rectangle(hand.x - 1.7 * u, hand.y - 6.0 * u, 3.4 * u, 5.2 * u, rgb((0.82, 0.24, 0.22), 1.0));
            for y in [-6.4, -1.2] {
                draw_rectangle(hand.x - 1.6 * u, hand.y + y * u, 3.2 * u, 0.9 * u, rgb((0.80, 0.82, 0.86), 1.0));
            }
            draw_rectangle(hand.x - 1.2 * u, hand.y - 5.4 * u, 0.7 * u, 4.2 * u, Color::new(1.0, 1.0, 1.0, 0.45));
        }
    }
    for i in 0..5 {
        let angle = time * 1.8 + i as f32 * std::f32::consts::TAU / 5.0;
        let size = (0.8 + 0.6 * (time * 9.0 + i as f32 * 2.0).sin()).max(0.2) * u;
        let (x, y) = (hand.x + angle.cos() * 7.0 * u, hand.y - 5.0 * u + angle.sin() * 5.5 * u);
        let gold = Color::new(1.0, 0.86, 0.35, 0.95);
        draw_line(x - size, y, x + size, y, 0.5 * u, gold);
        draw_line(x, y - size, x, y + size, 0.5 * u, gold);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hat(b: &Body, hat: Hat, head: Vec2, head_z: f32, lean_f: f32, head_r: f32, accent: Rgb, facing: bool) {
    let top = b.p(lean_f, 0.0, head_z + head_r * 0.8);
    let r = b.px(head_r);
    match hat {
        Hat::None => {}
        Hat::Straw => {
            let straw = (0.88, 0.76, 0.42);
            let brim = (r * 1.75, r * 0.62);
            draw_ellipse(top.x, top.y + r * 0.1, brim.0, brim.1, 0.0, rgb(shade(straw, 0.85), 1.0));
            draw_ellipse(top.x, top.y, brim.0 * 0.97, brim.1 * 0.92, 0.0, rgb(straw, 1.0));
            draw_circle(top.x, top.y - r * 0.35, r * 0.78, rgb(shade(straw, 1.05), 1.0));
            draw_ellipse(top.x, top.y - r * 0.05, r * 0.8, r * 0.26, 0.0, rgb((0.55, 0.25, 0.2), 1.0));
        }
        Hat::Cap => {
            let col = shade(accent, 0.8);
            draw_circle(top.x, top.y - r * 0.12, r * 1.0, rgb(col, 1.0));
            draw_circle(top.x - r * 0.3, top.y - r * 0.35, r * 0.4, rgb(shade(col, 1.25), 1.0));
            let visor = b.p(lean_f + 0.06, 0.0, head_z + head_r * 0.5);
            draw_ellipse(visor.x, visor.y + r * 0.1, r * 0.8, r * 0.26, 0.0, rgb(shade(col, 0.7), if facing { 1.0 } else { 0.0 }));
        }
        Hat::Denim => {
            let col = (0.20, 0.40, 0.45);
            draw_circle(top.x, top.y - r * 0.12, r * 1.06, rgb(shade(col, 0.82), 1.0));
            draw_circle(top.x, top.y - r * 0.18, r * 0.98, rgb(col, 1.0));
            draw_circle(top.x - r * 0.32, top.y - r * 0.45, r * 0.40, rgb(shade(col, 1.3), 1.0));
            if facing {
                let visor = b.p(lean_f + 0.065, 0.0, head_z + head_r * 0.52);
                draw_ellipse(visor.x, visor.y + r * 0.10, r * 0.98, r * 0.30, 0.0, rgb(shade(col, 0.6), 1.0));
                draw_ellipse(visor.x, visor.y + r * 0.02, r * 0.92, r * 0.22, 0.0, rgb(shade(col, 0.85), 1.0));
                // Schriftzug, auf diese Größe nur als helle Striche
                for (dx, dy, w) in [(-0.42, -0.62, 0.84), (-0.34, -0.38, 0.68)] {
                    draw_line(top.x + dx * r, top.y + dy * r, top.x + (dx + w) * r, top.y + dy * r, r * 0.13, rgb((0.80, 0.84, 0.80), 0.85));
                }
            }
        }
        Hat::Beret => {
            let col = (0.7, 0.18, 0.2);
            draw_ellipse(top.x + r * 0.15, top.y - r * 0.1, r * 1.25, r * 0.55, 0.12, rgb(col, 1.0));
            draw_circle(top.x + r * 0.2, top.y - r * 0.55, r * 0.14, rgb(shade(col, 0.6), 1.0));
        }
        Hat::Conductor => {
            let (blue, gold) = ((0.13, 0.2, 0.38), (0.9, 0.75, 0.25));
            let (cx, cy) = b.ground(lean_f, 0.0);
            frustum(b, cx, cy, 0.05, head_z + head_r + 2.8, 0.056, head_z + head_r * 0.55, blue);
            frustum(b, cx, cy, 0.057, head_z + head_r * 0.95, 0.058, head_z + head_r * 0.65, gold);
            if facing {
                let visor = b.p(lean_f + 0.06, 0.0, head_z + head_r * 0.62);
                draw_ellipse(visor.x, visor.y, r * 0.8, r * 0.22, 0.0, rgb((0.08, 0.08, 0.1), 1.0));
                draw_circle(visor.x, visor.y - r * 0.55, r * 0.17, rgb(gold, 1.0));
            }
        }
        Hat::Kerchief => {
            let col = (0.85, 0.3, 0.35);
            draw_circle(top.x, top.y - r * 0.05, r * 1.0, rgb(col, 1.0));
            let knot = b.p(lean_f - 0.06, 0.0, head_z + head_r * 0.2);
            draw_triangle(vec2(knot.x, knot.y), vec2(knot.x - r * 0.6, knot.y + r * 0.7), vec2(knot.x + r * 0.5, knot.y + r * 0.8), rgb(shade(col, 0.85), 1.0));
            draw_circle(top.x - r * 0.3, top.y - r * 0.3, r * 0.15, rgb((1.0, 0.95, 0.95), 1.0));
        }
    }
    let _ = head;
}

fn draw_gear(b: &Body, gear: Gear, arms: &[(Vec2, Vec2)], r: &Rig, time: f32) {
    let (left_hand, right_hand) = (arms[0].1, arms[1].1);
    match gear {
        Gear::None => {}
        Gear::Basket => {
            let h = left_hand;
            let w = b.px(3.2);
            draw_rectangle(h.x - w / 2.0, h.y, w, b.px(2.4), rgb((0.72, 0.52, 0.28), 1.0));
            draw_line(h.x - w / 2.0, h.y, h.x + w / 2.0, h.y, b.px(0.5), rgb((0.5, 0.34, 0.18), 1.0));
            draw_circle(h.x, h.y - b.px(0.6), b.px(1.5), rgb((0.9, 0.35, 0.3), 1.0));
            draw_circle(h.x + b.px(1.0), h.y - b.px(0.4), b.px(1.2), rgb((0.95, 0.8, 0.3), 1.0));
        }
        Gear::Shovel => {
            if r.tool.is_none() {
                let tip = right_hand + vec2(b.px(2.0), -b.px(11.0));
                draw_line(right_hand.x, right_hand.y, tip.x, tip.y, b.px(1.0), rgb((0.55, 0.38, 0.22), 1.0));
                draw_circle(tip.x, tip.y, b.px(1.6), rgb((0.66, 0.66, 0.7), 1.0));
            }
        }
        Gear::Bag => {
            let h = left_hand;
            draw_rectangle(h.x - b.px(1.8), h.y, b.px(3.6), b.px(3.0), rgb((0.45, 0.3, 0.2), 1.0));
            draw_rectangle(h.x - b.px(1.8), h.y, b.px(3.6), b.px(0.8), rgb((0.62, 0.42, 0.26), 1.0));
        }
        Gear::Flag => {
            let h = right_hand;
            let top = h + vec2(b.px(0.5), -b.px(10.0));
            draw_line(h.x, h.y, top.x, top.y, b.px(0.9), rgb((0.3, 0.25, 0.2), 1.0));
            let flap = (time * 6.0).sin() * b.px(0.8);
            draw_triangle(top, top + vec2(b.px(5.0), b.px(1.0) + flap), top + vec2(0.0, b.px(3.4)), rgb((0.86, 0.2, 0.2), 1.0));
        }
        Gear::Bucket => {
            let h = right_hand + vec2(0.0, b.px(2.0));
            draw_rectangle(h.x - b.px(1.8), h.y, b.px(3.6), b.px(2.6), rgb((0.55, 0.58, 0.62), 1.0));
            draw_rectangle(h.x - b.px(1.8), h.y, b.px(3.6), b.px(0.7), rgb((0.4, 0.42, 0.46), 1.0));
        }
        Gear::BottleBag => {
            let h = left_hand + vec2(0.0, b.px(0.6));
            for (dx, c) in [(-1.1, (0.36, 0.66, 0.42)), (0.9, (0.62, 0.42, 0.22))] {
                draw_rectangle(h.x + b.px(dx) - b.px(0.45), h.y - b.px(1.7), b.px(0.9), b.px(2.4), rgb(c, 1.0));
            }
            draw_rectangle(h.x - b.px(2.4), h.y, b.px(4.8), b.px(4.2), rgb((0.80, 0.70, 0.52), 1.0));
            draw_rectangle(h.x - b.px(2.4), h.y, b.px(4.8), b.px(0.7), rgb((0.62, 0.52, 0.36), 1.0));
        }
        Gear::Lantern => {
            let h = left_hand + vec2(0.0, b.px(1.5));
            draw_circle(h.x, h.y, b.px(3.0), Color::new(1.0, 0.9, 0.5, 0.2));
            draw_circle(h.x, h.y, b.px(1.4), Color::new(1.0, 0.92, 0.55, 1.0));
        }
    }
}

/// Fußwege aus Kies unter allem anderen.
pub fn draw_footpaths(paths: &[Vec<Pt>], iso: &Iso) {
    let sand = (0.84, 0.77, 0.58);
    for path in paths {
        for w in path.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-3 {
                continue;
            }
            let (nx, ny) = (-dy / len, dx / len);
            for (half, color, z) in [(0.27, shade(sand, 0.86), 0.05), (0.22, sand, 0.1)] {
                quad(
                    proj(iso, a.0 + nx * half, a.1 + ny * half, z),
                    proj(iso, b.0 + nx * half, b.1 + ny * half, z),
                    proj(iso, b.0 - nx * half, b.1 - ny * half, z),
                    proj(iso, a.0 - nx * half, a.1 - ny * half, z),
                    rgb(color, 1.0),
                );
            }
        }
        for p in path {
            let c = proj(iso, p.0, p.1, 0.1);
            draw_circle(c.x, c.y, 0.22 * iso.tile_h * iso.zoom * 0.9, rgb(sand, 1.0));
        }
    }
}
