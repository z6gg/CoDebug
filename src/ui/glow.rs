//! The light around the box you write in. It drifts slowly through the colours of the
//! logo, is brighter next to the mouse, and spreads from where you click.

use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{Color32, Event, Id, Mesh, Pos2, Rect, Sense, Shape, Ui, Vec2, pos2, vec2};

use super::intro::{soft, tint};
use super::parts::mix;
use super::theme::Pal;

pub struct Glow {
    pub bend: f32,
    /// how much there is when nobody touches the box
    pub rest: f32,
    pub power: f32,
}

#[derive(Clone, Copy)]
struct Feel {
    r: Rect,
    turn: f32,
    hover: f32,
    focus: f32,
    heat: f32,
    warm: f32,
    mouse: Pos2,
    from: Pos2,
}

/// The colours in a circle: 0 and 1 are the same place.
pub fn wheel(f: f32, p: &Pal) -> Color32 {
    const stops: [[u32; 3]; 6] = [
        [0x58d0d8, 0xff9a52, 0xffc247],
        [0x4ab4f0, 0xf0648c, 0xff6a35],
        [0x5a8cff, 0xa066f2, 0xff3a7c],
        [0x6aa6ff, 0x5a78ff, 0xb048ff],
        [0x4cc0e8, 0x4aa8ff, 0x4f86ff],
        [0x6ad8c8, 0x9a6cf4, 0xff5f9e],
    ];
    let x = f.rem_euclid(1.0) * 6.0;
    let i = x as usize % 6;
    mix(p.hue(stops[i]), p.hue(stops[(i + 1) % 6]), soft(x.fract()))
}

/// Points along a rounded box, each with the direction that leads away from it.
fn outline(r: Rect, bend: f32) -> Vec<(Pos2, Vec2)> {
    let r2 = r.shrink(bend);
    let mut v = vec![];
    let corners = [r2.right_bottom(), r2.left_bottom(), r2.left_top(), r2.right_top()];
    for (i, c) in corners.into_iter().enumerate() {
        for j in 0..=12 {
            let w = FRAC_PI_2 * (i as f32 + j as f32 / 12.0);
            let out = vec2(w.cos(), w.sin());
            v.push((c + out * bend, out));
        }
        // the straight side after it, in small steps so the colours can change along it
        let out = [vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(0.0, -1.0), vec2(1.0, 0.0)][i];
        let (a, b) = (c + out * bend, corners[(i + 1) % 4] + out * bend);
        let n = (a.distance(b) / 14.0) as usize;
        v.extend((1..n).map(|j| (a.lerp(b, j as f32 / n as f32), out)));
    }
    v
}

/// A band along the outline: `rows` are distances from the edge, `c` colours a point at one of them.
pub fn band(line: &[(Pos2, Vec2)], rows: &[f32], c: impl Fn(usize, f32) -> Color32) -> Shape {
    let mut m = Mesh::default();
    let (n, k) = (line.len() as u32, rows.len() as u32);
    for (i, (at, out)) in line.iter().enumerate() {
        for d in rows {
            m.colored_vertex(*at + *out * *d, c(i, *d));
        }
    }
    for i in 0..n {
        for q in 0..k - 1 {
            let (a, b) = (i * k + q, (i + 1) % n * k + q);
            m.add_triangle(a, a + 1, b);
            m.add_triangle(a + 1, b + 1, b);
        }
    }
    Shape::mesh(m)
}

/// The same light around something that is busy or waits for you, flowing by itself.
pub fn ring(ui: &Ui, p: &Pal, r: Rect, bend: f32, k: f32) {
    halo(ui, p, r, bend, k, 32.0);
}

/// Reaches `far` from the edge.
pub fn halo(ui: &Ui, p: &Pal, r: Rect, bend: f32, k: f32, far: f32) {
    if k < 0.01 {
        return;
    }
    let t = if p.still { 0.0 } else { ui.input(|i| i.time) as f32 % 1000.0 };
    if !p.still && ui.input(|i| i.viewport().focused != Some(false)) {
        ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    }
    let line = outline(r, bend);
    let seen: Vec<(Color32, f32)> = line
        .iter()
        .map(|(at, _)| {
            let to = *at - r.center();
            let turn = (to.y / r.height()).atan2(to.x / r.width()) / TAU;
            (wheel(turn + t * 0.05, p), k * (0.62 + 0.38 * (turn * TAU * 2.0 - t * 1.3).sin()))
        })
        .collect();
    let rows = [0.0, 0.1, 0.22, 0.38, 0.6, 0.8, 1.0].map(|d| d * far);
    ui.painter().add(band(&line, &rows, |i, d| tint(seen[i].0, seen[i].1 * 0.42 * (1.0 - d / far).powf(2.6), p)));
    ui.painter().add(band(&line, &[-1.8, -1.1, -0.3, 0.4], |i, d| {
        if d < -1.5 || d > 0.0 { Color32::TRANSPARENT } else { seen[i].0.gamma_multiply((seen[i].1 * 0.95).min(1.0)) }
    }));
}

/// Small sparks that fly off the box while the agent has a free hand.
fn sparks(ui: &Ui, p: &Pal, line: &[(Pos2, Vec2)]) {
    let t = ui.input(|i| i.time) as f32 % 1000.0;
    let rough = |x: f32| (x.sin() * 4375.85).rem_euclid(1.0);
    for n in 0..26 {
        let i = n as f32 + 1.0;
        // each one starts somewhere else every time
        let x = t * (0.2 + 0.2 * rough(i * 12.99)) + rough(i * 78.23);
        let (life, spot) = (x.fract(), rough(i * 37.7 + x.floor() * 11.3));
        let (at, out) = line[(spot * line.len() as f32) as usize % line.len()];
        let at = at + out * (4.0 + 26.0 * life) + vec2(4.0 * (t * 2.0 + i).sin(), -18.0 * life * life);
        let seen = (life * std::f32::consts::PI).sin() * p.free();
        ui.painter().circle_filled(at, 0.9 + 0.8 * rough(i * 5.1), tint(wheel(spot + t * 0.05, p), 0.9 * seen, p));
    }
}

impl Glow {
    /// Puts the light around what `add` draws. `id` is the text field inside, `add` returns its box.
    pub fn show<R>(self, ui: &mut Ui, p: &Pal, id: Id, add: impl FnOnce(&mut Ui) -> (R, Rect)) -> R {
        let key = id.with("feel");
        let was: Option<Feel> = ui.data(|d| d.get_temp(key));
        // anywhere on the box starts writing, the buttons on it come later and win
        let hit = was.is_some_and(|f| ui.interact(f.r, id.with("box"), Sense::CLICK).clicked());
        let under = ui.painter().add(Shape::Noop);
        let (out, r) = add(ui);
        // only now, because the field lets go of the focus when the click was next to it
        if hit {
            ui.memory_mut(|m| m.request_focus(id));
        }

        let mid = pos2(r.center().x, r.bottom());
        let mut f = was.unwrap_or(Feel { r, turn: 0.08, hover: 0.0, focus: 0.0, heat: 0.0, warm: 0.0, mouse: mid, from: mid });
        f.r = r;
        let on = ui.memory(|m| m.has_focus(id));
        let over = ui.rect_contains_pointer(r.expand(6.0));
        let (dt, mouse, typed, awake) = ui.input(|i| {
            let typed = i.events.iter().any(|e| matches!(e, Event::Text(_) | Event::Paste(_)));
            (i.unstable_dt.min(0.05), i.pointer.latest_pos(), typed, i.viewport().focused != Some(false))
        });
        let near = |speed: f32| 1.0 - (-dt * speed).exp();
        if let Some(m) = mouse.filter(|_| over) {
            f.mouse = if f.hover < 0.02 { m } else { f.mouse.lerp(m, near(12.0)) };
            if f.focus == 0.0 {
                f.from = m;
            }
        }
        if on && typed {
            f.heat = 1.0;
        }
        if p.still {
            (f.hover, f.focus, f.warm) = (0.0, on as u8 as f32, 0.0);
        } else {
            f.hover += (over as u8 as f32 - f.hover) * near(7.0);
            f.focus = (f.focus + if on { dt / 0.9 } else { -dt / 0.7 }).clamp(0.0, 1.0);
            f.heat *= (-dt * 1.4).exp();
            f.warm += (f.heat - f.warm) * near(5.0);
            f.turn = (f.turn + dt * (0.03 + 0.02 * f.warm) * p.by([0.5, 1.0, 2.6])).fract();
        }
        ui.data_mut(|d| d.insert_temp(key, f));
        if !p.still {
            if on || over || f.focus > 0.0 || f.hover > 0.01 {
                ui.ctx().request_repaint();
            } else if self.rest > 0.0 && awake {
                // it drifts so slowly that a few frames are enough
                ui.ctx().request_repaint_after_secs(if p.free() > 0.0 { 1.0 / 30.0 } else { 0.05 });
            }
        }
        // with a free hand two lights chase each other around the box
        let chase = if p.still || self.rest == 0.0 { 0.0 } else { p.free() };
        let lap = (ui.input(|i| i.time) * 0.22).fract() as f32;

        let line = outline(r, self.bend);
        let seen: Vec<(Color32, f32, f32)> = line
            .iter()
            .map(|(at, _)| {
                let to = *at - r.center();
                let turn = (to.y / r.height()).atan2(to.x / r.width()) / TAU;
                let c = wheel(turn + f.turn, p);
                let tail = |k: f32| (-(lap + k - turn).rem_euclid(1.0) * 15.0).exp();
                let run = chase * tail(0.0).max(tail(0.5));
                // the far side lights up a little later than where you clicked
                let far = at.distance(f.from) / r.width();
                let lit = soft(f.focus * 1.6 - far * 0.6);
                let spot = f.hover * (-(at.distance(f.mouse) / 150.0).powi(2)).exp();
                // at rest only a hint of it, and not evenly all around
                let rest = p.by([0.8, 1.0, 1.5])
                    * self.rest
                    * (0.75 + 0.25 * ((at.x - r.left()) / r.width() * TAU + f.turn * TAU * 2.0).sin())
                    * (1.0 - lit);
                let halo = rest * 0.15 + lit * (0.38 + 0.12 * f.warm) + spot * 0.16 + run * 0.24;
                let edge = rest * 0.26 + lit * 0.80 + spot * 0.70 + run * 0.95;
                (c, (halo * self.power).min(1.0), (edge * self.power).min(1.0))
            })
            .collect();
        let far = 34.0 + 22.0 * soft(f.focus) + 6.0 * f.warm;
        let rows = [0.0, 0.08, 0.18, 0.3, 0.45, 0.62, 0.8, 1.0].map(|d| d * far);
        let halo = band(&line, &rows, |i, d| tint(seen[i].0, seen[i].1 * (1.0 - d / far).powf(2.8), p));
        ui.painter().set(under, halo);
        let edge = band(&line, &[-1.9, -1.2, -0.3, 0.4], |i, d| {
            if d < -1.5 || d > 0.0 { Color32::TRANSPARENT } else { seen[i].0.gamma_multiply(seen[i].2) }
        });
        ui.painter().add(edge);
        if chase > 0.0 {
            sparks(ui, p, &line);
        }
        out
    }
}
