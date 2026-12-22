//! The start animation. Your colour comes in from the left and your friend's from the
//! right, the two screens draw themselves and connect, and the app opens through them.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use eframe::egui::{
    self, Align2, Color32, Id, Key, LayerId, Mesh, Order, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2, pos2, vec2,
};

use super::parts::{ease, mix};
use super::theme::{Pal, bold};
use super::{App, shell};

/// When the two screens connect, and when the name is written, in seconds.
const met: f32 = 1.7;
const told: f32 = 2.9;
/// The page fades for a moment, then the app opens through it.
const fade: f32 = 0.22;
const iris: f32 = 1.05;

pub struct Intro {
    pub t: f32,
    /// the first start, with the setup after it
    pub full: bool,
    pub step: usize,
    pub step_t: f32,
    pub dir: f32,
    pub out: Option<f32>,
    // where the logo is, how big, and how present the name and the colours are
    y: f32,
    size: f32,
    word: f32,
    glow: f32,
}

impl Intro {
    pub fn new(full: bool) -> Self {
        Self { t: 0.0, full, step: 0, step_t: 0.0, dir: 1.0, out: None, y: f32::NAN, size: 8.0, word: 1.0, glow: 1.0 }
    }

    /// Straight to the first question, for running the setup again.
    pub fn setup() -> Self {
        Self { t: 9.0, step: 1, word: 0.0, ..Self::new(true) }
    }

    pub fn go(&mut self, step: usize) {
        self.dir = if step > self.step { 1.0 } else { -1.0 };
        (self.step, self.step_t) = (step, 0.0);
    }

    pub fn leave(&mut self) {
        self.out.get_or_insert(0.0);
    }

    fn place(&mut self, r: Rect, dt: f32) {
        let (y, size, word, glow) = match self.step {
            0 if !self.full || self.t < told => (r.center().y, 8.0, 1.0, 1.0),
            0 => (r.center().y - 118.0, 7.0, 1.0, 1.0),
            5 => (r.top() + 104.0 + lower(r) * 0.7, 4.4, 0.0, 0.8),
            _ => (r.top() + 74.0 + lower(r), 2.4, 0.0, 0.42),
        };
        if self.y.is_nan() {
            (self.y, self.size) = (y, size);
        }
        let k = 1.0 - (-dt * 6.5).exp();
        for (v, to) in [(&mut self.y, y), (&mut self.size, size), (&mut self.word, word), (&mut self.glow, glow)] {
            *v += (to - *v) * k;
        }
    }
}

/// How far the setup moves down, so a tall window is not empty at the bottom.
pub fn lower(r: Rect) -> f32 {
    ((r.height() - 520.0) * 0.36).max(0.0)
}

fn span(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

pub fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// From your amber to your friend's blue, by way of the colours where they mix.
pub fn ramp(f: f32) -> Color32 {
    const stops: [(u8, u8, u8); 5] = [(255, 170, 84), (250, 104, 138), (156, 108, 255), (84, 146, 255), (62, 214, 214)];
    let x = f.clamp(0.0, 1.0) * 4.0;
    let i = (x as usize).min(3);
    let c = |n: usize| Color32::from_rgb(stops[n].0, stops[n].1, stops[n].2);
    mix(c(i), c(i + 1), x - i as f32)
}

/// On a dark page colours add up like light, on a light one they lie on top like ink.
fn tint(c: Color32, k: f32, p: &Pal) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    if p.dark {
        let f = |v: u8| (v as f32 * k) as u8;
        Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), 0)
    } else {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (k * 200.0) as u8)
    }
}

fn blob(m: &mut Mesh, at: Pos2, size: Vec2, c: Color32, k: f32, p: &Pal) {
    let (rings, seg) = (12, 44);
    let from = m.vertices.len() as u32;
    m.colored_vertex(at, tint(c, k, p));
    for i in 1..=rings {
        let f = i as f32 / rings as f32;
        let a = tint(c, k * (1.0 - f * f).powi(2), p);
        for j in 0..seg {
            let w = j as f32 / seg as f32 * TAU;
            m.colored_vertex(at + vec2(w.cos() * size.x, w.sin() * size.y) * f, a);
        }
    }
    for j in 0..seg {
        let n = (j + 1) % seg;
        m.add_triangle(from, from + 1 + j, from + 1 + n);
        for i in 0..rings - 1 {
            let (a, b) = (from + 1 + i * seg, from + 1 + (i + 1) * seg);
            m.add_triangle(a + j, b + j, b + n);
            m.add_triangle(a + j, b + n, a + n);
        }
    }
}

/// Slow lights behind everything. `come` brings them in from both sides.
fn aurora(paint: &Painter, r: Rect, p: &Pal, time: f32, come: f32, k: f32) {
    let (w, h) = (r.width(), r.height());
    let mut m = Mesh::default();
    let away = (1.0 - soft(come)) * 0.45;
    for (i, (x, y, hue, big)) in [
        (0.16, 0.66, 0.0, 0.46),
        (0.34, 0.24, 0.27, 0.34),
        (0.52, 0.86, 0.5, 0.40),
        (0.84, 0.36, 0.76, 0.46),
        (0.72, 0.92, 1.0, 0.32),
    ]
    .into_iter()
    .enumerate()
    {
        let a = time * (0.23 + i as f32 * 0.04) + i as f32 * 1.9;
        let side = if x < 0.5 { -away } else { away };
        let at = r.min + vec2((x + side + a.sin() * 0.05) * w, (y + (a * 1.3).cos() * 0.07) * h);
        blob(&mut m, at, vec2(w * big, h * big * 1.25), ramp(hue), k * 0.30 * soft(come), p);
    }
    // three ribbons of light that wave across the window
    let cols = 80;
    for j in 0..3 {
        let n = j as f32;
        let from = m.vertices.len() as u32;
        for i in 0..=cols {
            let f = i as f32 / cols as f32;
            let edge = f.min(1.0 - f);
            let seen = soft(span(come * 0.8 - edge, 0.0, 0.22));
            let wave = (f * TAU * 0.8 + time * 0.36 + n * 1.7).sin() * 0.10 + (f * TAU * 1.9 - time * 0.27 + n).sin() * 0.045;
            let y = r.top() + h * (0.30 + 0.2 * n + wave);
            let tall = h * (0.17 + 0.06 * (f * 5.0 + time * 0.4 + n * 2.0).sin());
            let lit = 0.65 + 0.35 * (f * 9.0 - time * 0.7 + n * 2.3).sin();
            for (o, a) in [(-1.0, 0.0), (-0.5, 0.28), (0.0, 1.0), (0.22, 0.4), (0.6, 0.0)] {
                m.colored_vertex(pos2(r.left() + f * w, y + o * tall), tint(ramp(f), a * k * 0.17 * seen * lit, p));
            }
        }
        for i in 0..cols {
            for q in 0..4 {
                let a = from + i * 5 + q;
                m.add_triangle(a, a + 1, a + 5);
                m.add_triangle(a + 1, a + 6, a + 5);
            }
        }
    }
    paint.add(Shape::mesh(m));
}

/// Half of a screen's outline, from its outer side over the top to its inner side.
fn half(at: Pos2, size: Vec2, bend: f32, side: f32, flip: f32) -> Vec<Pos2> {
    let (x, y) = (size.x / 2.0, size.y / 2.0);
    let bend = bend.min(x).min(y);
    let put = |a: f32, b: f32| at + vec2(a * side, -b * flip);
    let mut v = vec![put(x, 0.0)];
    for (cx, from) in [(x - bend, 0.0), (bend - x, FRAC_PI_2)] {
        for i in 0..=10 {
            let w = from + FRAC_PI_2 * i as f32 / 10.0;
            v.push(put(cx + bend * w.cos(), y - bend + bend * w.sin()));
        }
    }
    v.push(put(-x, 0.0));
    v
}

fn part(v: &[Pos2], t: f32) -> Vec<Pos2> {
    let all: f32 = v.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = all * t;
    let mut out = vec![v[0]];
    for w in v.windows(2) {
        let d = w[0].distance(w[1]);
        if d >= left {
            out.push(w[0].lerp(w[1], if d > 0.0 { left / d } else { 1.0 }));
            break;
        }
        left -= d;
        out.push(w[1]);
    }
    out
}

/// The app's sign: two screens and the line between them. At size 1 it is the one in the title bar.
pub fn mark(paint: &Painter, at: Pos2, size: f32, p: &Pal, draw: f32, link: f32) {
    let wide = 1.8 * size;
    if link > 0.0 {
        for side in [-1.0, 1.0] {
            let x = side * 3.4 * size;
            paint.line_segment([at + vec2(x, 0.0), at + vec2(x * (1.0 - link), 0.0)], Stroke::new(wide, p.muted));
        }
    }
    for (side, c) in [(-1.0, p.you), (1.0, p.friend)] {
        let mid = at + vec2(side * 8.0 * size, 0.0);
        let s = vec2(10.0, 9.0) * size - Vec2::splat(wide);
        let halves = [1.0, -1.0].map(|flip| half(mid, s, 3.0 * size - wide / 2.0, side, flip));
        if draw >= 1.0 {
            let mut v = halves[0].clone();
            v.extend(halves[1].iter().rev().skip(1));
            v.pop();
            paint.add(Shape::closed_line(v, Stroke::new(wide, c)));
        } else if draw > 0.0 {
            for v in &halves {
                paint.add(Shape::line(part(v, draw), Stroke::new(wide, c)));
            }
        }
    }
}

/// The spark when the two sides connect. `t` is the time since.
fn spark(paint: &Painter, at: Pos2, size: f32, p: &Pal, t: f32) {
    if !(0.0..1.4).contains(&t) {
        return;
    }
    let mut m = Mesh::default();
    let flash = (1.0 - t / 0.7).max(0.0).powi(2);
    blob(&mut m, at, Vec2::splat(size * (14.0 + 30.0 * ease(t))), ramp(0.5), flash * 0.55, p);
    paint.add(Shape::mesh(m));
    for (late, wide) in [(0.0, 2.5), (0.12, 1.2)] {
        let k = span(t, late, 1.1 + late);
        if k > 0.0 {
            let c = ramp(0.35 + late * 3.0).gamma_multiply((1.0 - k).powi(2) * 0.8);
            paint.circle_stroke(at, size * (3.0 + 46.0 * ease(k)), Stroke::new(wide, c));
        }
    }
    for i in 0..34 {
        // scattered by the golden angle, so it looks random but is the same every time
        let (w, n) = (i as f32 * 2.4, (i * 7 % 13) as f32 / 13.0);
        let k = span(t, 0.0, 0.7 + n * 0.6);
        let dir = vec2(w.cos(), w.sin() * 0.7);
        let far = size * (4.0 + (16.0 + 26.0 * n) * ease(k));
        let c = ramp((dir.x + 1.0) / 2.0).gamma_multiply(1.0 - k);
        paint.circle_filled(at + dir * far, (1.0 - k) * (1.4 + 2.0 * n), c);
    }
}

fn word(paint: &Painter, at: Pos2, p: &Pal, t: f32, k: f32) {
    if t <= 0.0 || k < 0.01 {
        return;
    }
    let name = "CoDebug";
    let wide = |s: &str| paint.layout_no_wrap(s.to_owned(), bold(46.0), p.text).size().x;
    let left = at.x - wide(name) / 2.0;
    for (i, c) in name.char_indices() {
        let e = ease(span(t, i as f32 * 0.055, i as f32 * 0.055 + 0.5));
        let ink = p.text.gamma_multiply(e * k);
        paint.text(pos2(left + wide(&name[..i]), at.y + (1.0 - e) * 22.0), Align2::LEFT_CENTER, c, bold(46.0), ink);
    }
}

impl App {
    /// Draws the intro instead of the app. False once the app itself should be drawn.
    pub fn intro_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) -> bool {
        let still = self.cfg.still;
        let Some(i) = &mut self.intro else { return false };
        // a slow first frame should not swallow half of the animation
        let dt = ui.input(|s| s.unstable_dt).min(0.05);
        if still {
            i.t = 9.0;
            i.step_t = 9.0;
            if !i.full || i.out.is_some() {
                self.intro = None;
                return false;
            }
        }
        i.t += if i.full { dt } else { dt * 2.6 };
        i.step_t += dt;
        if !i.full && i.t > told {
            i.leave();
        }
        if let Some(o) = &mut i.out {
            *o += dt;
            if *o >= fade {
                return false;
            }
        }
        ui.ctx().request_repaint();
        let r = ui.max_rect();
        i.place(r, if still { 9.0 } else { dt });
        let (t, full, seen) = (i.t, i.full, 1.0 - i.out.unwrap_or(0.0) / fade);
        let at = pos2(r.center().x, i.y);
        let paint = ui.painter().clone();
        paint.rect_filled(r, 0, p.bg);
        aurora(&paint, r, p, if still { 3.0 } else { t }, span(t, 0.0, 1.5), i.glow);
        let link = soft(span(t, met - 0.3, met));
        mark(&paint, at, i.size, p, soft(span(t, 0.45, 1.45)), link);
        spark(&paint, at, i.size, p, t - met);
        if t > met + 1.5 && !still {
            // something is always being said on the line
            let k = (t * 0.45).fract() * 2.0;
            let x = if k < 1.0 { soft(k) } else { 1.0 - soft(k - 1.0) } * 2.0 - 1.0;
            paint.circle_filled(at + vec2(x * 2.6 * i.size, 0.0), 0.55 * i.size, p.text);
        }
        word(&paint, at + vec2(0.0, i.size * 4.5 + 48.0), p, t - met - 0.05, i.word * seen.max(1.0 - i.step as f32));

        let bar = Rect::from_min_size(r.min, vec2(r.width(), shell::tall));
        shell::window_bar(ui, p, bar);
        if full && t > told {
            self.setup_page(ui, p, now, soft(span(t, told + 0.1, told + 0.7)) * seen);
        } else {
            let rest = Rect::from_min_max(bar.left_bottom(), r.max);
            let hit = ui.interact(rest, Id::unique("intro-skip"), egui::Sense::click()).clicked();
            let key = ui.input(|s| s.key_pressed(Key::Enter) || s.key_pressed(Key::Space) || s.key_pressed(Key::Escape));
            if let Some(i) = self.intro.as_mut().filter(|_| hit || key) {
                if full {
                    i.t = told + 0.1;
                } else {
                    i.leave();
                }
            }
        }
        true
    }

    /// The last act, on top of the running app: a ring of light opens and the logo flies to its place.
    pub fn curtain(&mut self, ctx: &egui::Context, p: &Pal) {
        let Some(i) = &self.intro else { return };
        let k = (i.out.unwrap_or(0.0) - fade) / iris;
        if k >= 1.0 {
            self.intro = None;
            return;
        }
        ctx.request_repaint();
        let r = ctx.viewport_rect();
        let paint = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("curtain")));
        let from = pos2(r.center().x, i.y);
        let far = r.size().length();
        let open = far * soft(k).powf(1.35);
        let mut m = Mesh::default();
        let seg = 120;
        let ring = |m: &mut Mesh, stops: &[(f32, &dyn Fn(f32) -> Color32)]| {
            let a = m.vertices.len() as u32;
            let n = stops.len() as u32;
            for j in 0..=seg {
                let w = j as f32 / seg as f32 * TAU;
                for (d, c) in stops {
                    m.colored_vertex(from + vec2(w.cos(), w.sin()) * d.max(0.0), c((w.cos() + 1.0) / 2.0));
                }
            }
            for j in 0..seg {
                for q in 0..n - 1 {
                    let v = a + j * n + q;
                    m.add_triangle(v, v + 1, v + n);
                    m.add_triangle(v + 1, v + n + 1, v + n);
                }
            }
        };
        let (clear, full) = (|_: f32| Color32::TRANSPARENT, |_: f32| p.bg);
        ring(&mut m, &[(open - 40.0, &clear), (open + 70.0, &full), (far * 2.5, &full)]);
        paint.add(Shape::mesh(m));
        let dim = (1.0 - k).powf(1.6);
        aurora(&paint, r, p, i.t, 1.0, i.glow * dim);
        let mut m = Mesh::default();
        let lit = |f: f32| tint(ramp(f), 0.75 * (k * 8.0).min(1.0) * dim, p);
        let none = |f: f32| tint(ramp(f), 0.0, p);
        ring(&mut m, &[(open - 150.0, &none), (open - 4.0, &lit), (open + 60.0, &none)]);
        paint.add(Shape::mesh(m));

        let fly = soft(span(k, 0.05, 0.85));
        let to = shell::mark_at(r);
        let lift = (fly * PI).sin() * 26.0;
        let at = from.lerp(to, fly) - vec2(0.0, lift);
        let size = i.size + (1.0 - i.size) * fly;
        mark(&paint, at, size, p, 1.0, 1.0);
        word(&paint, from + vec2(0.0, i.size * 4.5 + 48.0), p, 9.0, i.word * (1.0 - span(k, 0.0, 0.25)));
    }
}
