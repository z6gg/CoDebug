//! Light that rises from the bottom of the page in slow waves while something is on its way.

use std::f32::consts::TAU;

use eframe::egui::{Color32, Context, Mesh, Painter, Rect, Shape, pos2};

use super::intro::tint;
use super::motion::pull;
use super::parts::mix;
use super::theme::Pal;

#[derive(Default)]
pub struct Tide {
    /// how far up the page it reaches, 1 is the top
    level: f32,
    speed: f32,
    power: f32,
    clock: f32,
}

/// The colours along the top of the waves, from yours to your friend's. Each for an agent that
/// only reads, asks, or works freely.
const tops: [[u32; 3]; 5] = [
    [0x58c8d8, 0xff8a3c, 0xffb02e],
    [0x4aa8f0, 0xf0508c, 0xff5530],
    [0x5a86ff, 0xa03cf0, 0xff2e86],
    [0x5aa0ff, 0x5a5cff, 0x9a3cff],
    [0x60c8e8, 0x4a9aff, 0x3f8cff],
];
const deeps: [[u32; 3]; 5] = [
    [0x1f6a90, 0xd0266a, 0xe04a1a],
    [0x2560b0, 0xa0289a, 0xd0206a],
    [0x2a4ac0, 0x5a28d0, 0x9a1ec0],
    [0x2a58c8, 0x3a2bd8, 0x4a2be0],
    [0x2a80b0, 0x2b4bd8, 0x2a50e0],
];

fn between(stops: &[[u32; 3]; 5], u: f32, p: &Pal) -> Color32 {
    let x = u.clamp(0.0, 1.0) * 4.0;
    let i = (x as usize).min(3);
    mix(p.hue(stops[i]), p.hue(stops[i + 1]), x - i as f32)
}

/// The colour of the light, from the left edge to the right one.
pub fn along(p: &Pal, u: f32) -> Color32 {
    between(&tops, u, p)
}

/// Three sines that never line up the same way twice, about -1 to 1.
fn wave(i: f32, u: f32, t: f32) -> f32 {
    0.55 * (TAU * (u * (0.7 + 0.13 * i) + t * (0.045 + 0.008 * i)) + 1.7 * i).sin()
        + 0.30 * (TAU * (u * (1.6 - 0.1 * i) - t * 0.06) + 2.9 * i).sin()
        + 0.15 * (TAU * (u * 3.1 + t * 0.09) + 0.8 * i).sin()
}

impl Tide {
    /// Moves towards `level` and `power`.
    pub fn go(&mut self, ctx: &Context, (level, power): (f32, f32), still: bool) {
        if still {
            (self.level, self.speed, self.power) = (level, 0.0, power);
            return;
        }
        let dt = ctx.input(|i| i.unstable_dt).min(0.05);
        pull(&mut self.level, &mut self.speed, level, dt, 3.2);
        self.power += (power - self.power) * (1.0 - (-dt * 2.4).exp());
        self.clock += dt * (1.0 + 2.5 * self.speed.abs());
        if level == 0.0 && self.level < 0.004 {
            (self.level, self.speed, self.power) = (0.0, 0.0, 0.0);
        } else if (self.level - level).abs() + self.speed.abs() < 0.01 {
            // slow enough for fewer frames
            ctx.request_repaint_after_secs(1.0 / 30.0);
        } else {
            ctx.request_repaint();
        }
    }

    /// Stays as high as it is and only flows on.
    pub fn drift(&mut self, dt: f32) {
        self.clock += dt;
    }

    /// `bend` is the roundness of the lower corners of `r`.
    pub fn draw(&self, paint: &Painter, r: Rect, bend: f32, p: &Pal) {
        if self.level < 0.004 || self.power < 0.01 {
            return;
        }
        let (t, high) = (self.clock, r.height() * self.level);
        let power = self.power * if p.dark { 1.0 } else { 0.62 };
        let near = [0.0, 0.08, 0.2, 0.4, 0.66, 1.0].map(|k| k * bend);
        let n = (r.width() / 18.0) as usize;
        let mid = (1..n).map(|i| bend + (r.width() - 2.0 * bend) * i as f32 / n as f32);
        let cols: Vec<f32> = near.into_iter().chain(mid).chain(near.into_iter().rev().map(|d| r.width() - d)).collect();
        let floor = |x: f32| {
            let d = bend - x.min(r.width() - x).min(bend);
            r.bottom() - bend + (bend * bend - d * d).max(0.0).sqrt()
        };
        let crest = |i: f32, u: f32| r.bottom() - high * (0.94 - 0.16 * i + 0.15 * wave(i, u, t));
        let top = |u: f32| along(p, u);
        let deep = |u: f32| between(&deeps, u, p);

        let mut m = Mesh::default();
        // rows of (height, colour) for every column, joined into one sheet
        let mut sheet = |rows: usize, at: &dyn Fn(f32, usize) -> (f32, Color32)| {
            let from = m.vertices.len() as u32;
            for x in &cols {
                for q in 0..rows {
                    let (y, c) = at(x / r.width(), q);
                    m.colored_vertex(pos2(r.left() + x, y.min(floor(*x))), c);
                }
            }
            let k = rows as u32;
            for i in 0..cols.len() as u32 - 1 {
                for q in 0..k - 1 {
                    let (a, b) = (from + i * k + q, from + (i + 1) * k + q);
                    m.add_triangle(a, a + 1, b);
                    m.add_triangle(a + 1, b + 1, b);
                }
            }
        };
        sheet(4, &|u, q| {
            let f = q as f32 / 3.0;
            (r.bottom() - high * 0.9 * (1.0 - f), tint(deep(u), 0.30 * power * f * f, p))
        });
        for n in 0..5 {
            let i = n as f32;
            const steps: [(f32, f32); 7] =
                [(0.13, 0.0), (0.05, 0.22), (0.0, 1.0), (-0.09, 0.62), (-0.26, 0.32), (-0.55, 0.12), (-1.2, 0.0)];
            sheet(steps.len(), &|u, q| {
                let (up, k) = steps[q];
                let fold = 0.56 + 0.44 * (TAU * (u * (0.9 + 0.2 * i) - t * 0.05) + 2.1 * i).sin();
                let v = u + 0.05 * i - 0.1 + 0.06 * (t * 0.21 + i).sin();
                let c = mix(top(v), deep(v), if up < 0.0 { -up * 2.4 } else { 0.0 });
                (crest(i, u) - high * up, tint(c, 0.25 * power * k * fold, p))
            });
        }
        // fine threads that follow the waves
        for n in 0..14 {
            let s = n as f32 / 13.0;
            sheet(3, &|u, q| {
                let y = crest(s * 4.0, u) + high * 0.035 * (TAU * (u * 2.2 + t * 0.07 + s * 1.3)).sin();
                let seen = (0.5 + 0.5 * (TAU * (u * 1.3 - t * 0.04 + s * 0.9)).sin()) * (1.0 - 0.5 * s);
                let k = if q == 1 { 0.30 * power * seen } else { 0.0 };
                (y + (q as f32 - 1.0) * 1.1, tint(top(u + 0.04), k, p))
            });
        }
        paint.add(Shape::mesh(m));
    }
}
