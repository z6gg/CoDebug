//! The light around the box you write in. It drifts slowly through the colours of the
//! logo, is brighter next to the mouse and while you write, and reaches further into the page the
//! more the agent may do.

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
fn band(line: &[(Pos2, Vec2)], rows: &[f32], c: impl Fn(usize, f32) -> Color32) -> Shape {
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
    let far = 32.0;
    let rows = [0.0, 0.1, 0.22, 0.38, 0.6, 0.8, 1.0].map(|d| d * far);
    ui.painter().add(band(&line, &rows, |i, d| tint(seen[i].0, seen[i].1 * 0.42 * (1.0 - d / far).powf(2.6), p)));
    ui.painter().add(band(&line, &[-1.8, -1.1, -0.3, 0.4], |i, d| {
        if d < -1.5 || d > 0.0 { Color32::TRANSPARENT } else { seen[i].0.gamma_multiply((seen[i].1 * 0.95).min(1.0)) }
    }));
}

impl Glow {
    /// Puts the light around what `add` draws. `id` is the text field inside, `add` returns its box.
    pub fn show<R>(self, ui: &mut Ui, p: &Pal, id: Id, add: impl FnOnce(&mut Ui) -> (R, Rect)) -> R {
        let key = id.with("feel");
        let was: Option<Feel> = ui.data(|d| d.get_temp(key));
        // anywhere on the box starts writing, the buttons on it come later and win
        let hit = was.is_some_and(|f| ui.interact(f.r, id.with("box"), Sense::CLICK).clicked());
        // it may leave the part of the page the box is in, but not the page
        let page = ui.data(|d| d.get_temp(Id::unique("page-rect"))).unwrap_or(ui.clip_rect());
        let mut back = ui.painter().clone();
        back.set_clip_rect(page);
        let under = back.add(Shape::Noop);
        let (out, r) = add(ui);
        // only now, because the field lets go of the focus when the click was next to it
        if hit {
            ui.memory_mut(|m| m.request_focus(id));
        }

        let mid = pos2(r.center().x, r.bottom());
        let mut f = was.unwrap_or(Feel { r, turn: 0.08, hover: 0.0, focus: 0.0, heat: 0.0, warm: 0.0, mouse: mid });
        f.r = r;
        let on = ui.memory(|m| m.has_focus(id));
        let over = ui.rect_contains_pointer(r.expand(6.0));
        let (dt, long, mouse, typed, front) = ui.input(|i| {
            let typed = i.events.iter().any(|e| matches!(e, Event::Text(_) | Event::Paste(_)));
            (i.unstable_dt.min(0.05), i.unstable_dt.min(0.12), i.pointer.latest_pos(), typed, i.viewport().focused != Some(false))
        });
        let near = |speed: f32| 1.0 - (-dt * speed).exp();
        if let Some(m) = mouse.filter(|_| over) {
            f.mouse = if f.hover < 0.02 { m } else { f.mouse.lerp(m, near(12.0)) };
        }
        if on && typed {
            f.heat = 1.0;
        }
        if p.still {
            (f.hover, f.focus, f.warm) = (0.0, on as u8 as f32, 0.0);
        } else {
            f.hover += (over as u8 as f32 - f.hover) * near(7.0);
            f.focus = (f.focus + if on { dt / 0.5 } else { -dt / 0.6 }).clamp(0.0, 1.0);
            f.heat *= (-dt * 1.4).exp();
            f.warm += (f.heat - f.warm) * near(5.0);
            f.turn = (f.turn + long * (0.03 + 0.02 * f.warm)).fract();
        }
        ui.data_mut(|d| d.insert_temp(key, f));
        if !p.still {
            let aim = |to: bool, at: f32| (to as u8 as f32 - at).abs() > 0.01;
            let chase = over && mouse.is_some_and(|m| m.distance(f.mouse) > 0.5);
            // it rests when nobody has touched the app for a while
            let used: f64 = ui.data(|d| d.get_temp(Id::unique("touched"))).unwrap_or(0.0);
            let awake = front && ui.input(|i| i.time) - used < 20.0;
            if aim(on, f.focus) || aim(over, f.hover) || chase {
                ui.ctx().request_repaint();
            } else if f.heat.max(f.warm) > 0.02 {
                ui.ctx().request_repaint_after_secs(1.0 / 30.0);
            } else if awake && (on || over || self.rest > 0.0) {
                // it drifts so slowly that a few frames are enough
                ui.ctx().request_repaint_after_secs(0.1);
            }
        }

        let line = outline(r, self.bend);
        let seen: Vec<(Color32, f32, f32, f32)> = line
            .iter()
            .map(|(at, _)| {
                let to = *at - r.center();
                let turn = (to.y / r.height()).atan2(to.x / r.width()) / TAU;
                let c = wheel(turn + f.turn, p);
                let lit = soft(f.focus);
                let spot = f.hover * (-(at.distance(f.mouse) / 150.0).powi(2)).exp();
                // not evenly all around
                let base = self.rest * (0.75 + 0.25 * ((at.x - r.left()) / r.width() * TAU + f.turn * TAU * 2.0).sin());
                let rest = base * p.by([1.0, 1.35, 1.8]) * (1.0 - lit);
                let halo = rest * 0.15 + lit * (0.38 + 0.12 * f.warm) + spot * 0.16;
                let edge = rest * 0.26 + lit * 0.80 + spot * 0.70;
                (c, (halo * self.power).min(1.0), (edge * self.power).min(1.0), base * p.by([0.06, 0.1, 0.28]))
            })
            .collect();
        let far = 34.0 + 22.0 * soft(f.focus) + 6.0 * f.warm;
        let rows = [0.0, 0.08, 0.18, 0.3, 0.45, 0.62, 0.8, 1.0].map(|d| d * far);
        let halo = band(&line, &rows, |i, d| tint(seen[i].0, seen[i].1 * (1.0 - d / far).powf(2.8), p));
        // and a wide soft one that lights up the page behind the box
        let deep = p.by([60.0, 90.0, 190.0]);
        let rows = [0.0, 0.05, 0.11, 0.18, 0.26, 0.35, 0.45, 0.56, 0.68, 0.83, 1.0].map(|d| d * deep);
        let air = band(&line, &rows, |i, d| tint(seen[i].0, seen[i].3 * (1.0 - d / deep).powf(2.2), p));
        back.set(under, Shape::Vec(vec![air, halo]));
        let edge = band(&line, &[-1.9, -1.2, -0.3, 0.4], |i, d| {
            if d < -1.5 || d > 0.0 { Color32::TRANSPARENT } else { seen[i].0.gamma_multiply(seen[i].2) }
        });
        ui.painter().add(edge);
        out
    }
}
