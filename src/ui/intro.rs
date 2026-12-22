//! The start animation. Soft light in your colour and your friend's fades in, the two
//! tiles of the logo circle in to each other, and the app comes in under them.

use std::f32::consts::TAU;

use eframe::egui::{self, Align2, Color32, Id, Key, LayerId, Mesh, Order, Painter, Pos2, Rect, Shape, Ui, Vec2, pos2, vec2};

use super::logo::Duo;
use super::motion::Glider;
use super::parts::mix;
use super::theme::{Pal, bold, hex};
use super::{App, shell};

/// When the two tiles meet, and when the name is written, in seconds.
const met: f32 = 1.35;
const told: f32 = 2.3;
/// The page fades for a moment, then the app comes in.
const fade: f32 = 0.2;
const lift: f32 = 1.5;
/// How fast the logo travels.
const pace: f32 = 7.5;
/// How long closing takes.
const bye: f32 = 1.7;

pub struct Intro {
    pub t: f32,
    /// for the light, which keeps its slow pace when the rest is sped up
    clock: f32,
    /// the first start, with the setup after it
    pub full: bool,
    pub step: usize,
    pub step_t: f32,
    pub dir: f32,
    pub out: Option<f32>,
    logo: Option<Duo>,
    // where the logo belongs on this page and how big, which the name follows,
    // and how present the name and the colours are
    y: Glider,
    size: Glider,
    word: f32,
    glow: f32,
}

impl Intro {
    pub fn new(full: bool) -> Self {
        Self {
            t: 0.0,
            clock: 0.0,
            full,
            step: 0,
            step_t: 0.0,
            dir: 1.0,
            out: None,
            logo: None,
            y: Glider::new(f32::NAN),
            size: Glider::new(f32::NAN),
            word: 1.0,
            glow: 1.0,
        }
    }

    /// Straight to the first question, for running the setup again.
    pub fn setup() -> Self {
        Self { t: 9.0, clock: 9.0, step: 1, word: 0.0, ..Self::new(true) }
    }

    pub fn go(&mut self, step: usize) {
        self.dir = if step > self.step { 1.0 } else { -1.0 };
        (self.step, self.step_t) = (step, 0.0);
    }

    pub fn leave(&mut self) {
        self.out.get_or_insert(0.0);
    }

    fn place(&mut self, r: Rect, dt: f32, still: bool) {
        // one time around for each trip. It leaves the middle before it has quite stopped there
        let (y, size, turn, word, glow) = match self.step {
            0 if !self.full || self.t < met + 0.45 => (r.center().y - 34.0, 148.0, 0.0, 1.0, 1.0),
            0 => (r.center().y - 138.0, 124.0, 1.0, 1.0, 1.0),
            5 => (r.top() + 104.0 + lower(r) * 0.7, 76.0, 3.0, 0.0, 0.85),
            _ => (r.top() + 74.0 + lower(r) - 6.0, 52.0, 2.0, 0.0, 0.5),
        };
        if still || self.y.at.is_nan() {
            (self.y, self.size) = (Glider::new(y), Glider::new(size));
        }
        self.y.go(y, dt, pace);
        self.size.go(size, dt, pace);
        let at = pos2(r.center().x, y);
        if still {
            self.logo = Some(Duo::new(at, size, turn));
        }
        // the setup that is run again takes the logo out of the title bar
        let logo = self.logo.get_or_insert_with(|| match self.t < 1.0 {
            true => Duo::apart(at, size),
            false => Duo::new(shell::mark_at(r), shell::logo, turn - 1.0),
        });
        match self.out {
            Some(_) => logo.go(shell::mark_at(r), shell::logo, turn + 1.0, dt, pace),
            None => logo.go(at, size, turn, dt, pace),
        }
        let dt = if still { 9.0 } else { dt };
        let near = |speed: f32| 1.0 - (-dt * speed).exp();
        self.word += (word - self.word) * near(6.5);
        self.glow += (glow - self.glow) * near(1.4);
    }
}

/// How far the setup moves down, so a tall window is not empty at the bottom.
pub fn lower(r: Rect) -> f32 {
    ((r.height() - 520.0) * 0.36).max(0.0)
}

pub fn span(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

pub fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// On a dark page colours add up like light, on a light one they lie on top like ink.
pub fn tint(c: Color32, k: f32, p: &Pal) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    if p.dark {
        let f = |v: u8| (v as f32 * k) as u8;
        Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), 0)
    } else {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (k * 200.0) as u8)
    }
}

fn blob(m: &mut Mesh, at: Pos2, size: Vec2, (c, edge): (Color32, Color32), k: f32, p: &Pal) {
    let (rings, seg) = (22, 64);
    let from = m.vertices.len() as u32;
    m.colored_vertex(at, tint(c, k, p));
    for i in 1..=rings {
        let f = i as f32 / rings as f32;
        // the rim leans to another colour, or a dim orange is just brown
        let a = tint(mix(c, edge, soft(f * 1.5)), k * (1.0 - f * f).powi(3), p);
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

/// Two slow lights, yours from the lower left and your friend's from the upper right,
/// and a third colour where they mix. `come` brings them in.
fn lights(paint: &Painter, r: Rect, p: &Pal, time: f32, come: f32, k: f32) {
    const all: [(f32, f32, f32, f32, u32, u32); 3] = [
        (0.02, 1.02, 0.62, 0.62, 0xff8a3c, 0xd0266a),
        (0.98, -0.02, 0.62, 0.62, 0x4a86ff, 0x4b2bd8),
        (0.50, 1.16, 0.46, 0.40, 0xa03cf0, 0x5a28d0),
    ];
    let (w, h) = (r.width(), r.height());
    let mut m = Mesh::default();
    for (i, (x, y, big, lit, c, edge)) in all.into_iter().enumerate() {
        let a = time * (0.24 + i as f32 * 0.05) + i as f32 * 1.9;
        let away = (1.0 - glide(come)) * if x < 0.5 { -0.35 } else { 0.35 };
        let at = r.min + vec2((x + away + a.sin() * 0.05) * w, (y + (a * 1.3).cos() * 0.05) * h);
        let size = vec2(w * big, h * big * 1.35) * (1.0 + 0.06 * (a * 0.8).sin());
        blob(&mut m, at, size, (hex(c), hex(edge)), k * lit * soft(come), p);
    }
    paint.add(Shape::mesh(m));
}

/// Fast at first, then a long soft stop.
pub fn glide(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

fn word(paint: &Painter, at: Pos2, p: &Pal, t: f32, k: f32) {
    let e = glide(t / 0.8);
    if t > 0.0 && k > 0.01 {
        paint.text(
            at + vec2(0.0, (1.0 - e) * 14.0),
            Align2::CENTER_CENTER,
            "CoDebug",
            bold(46.0),
            p.text.gamma_multiply(soft(t / 0.6) * k),
        );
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
        i.t += if i.full { dt } else { dt * 1.5 };
        i.step_t += dt;
        i.clock += dt;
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
        i.place(r, dt, still);
        let (t, full, seen) = (i.t, i.full, 1.0 - i.out.unwrap_or(0.0) / fade);
        let at = pos2(r.center().x, i.y.at);
        let paint = ui.painter().clone();
        paint.rect_filled(r, 0, p.bg);
        lights(&paint, r, p, if still { 3.0 } else { i.clock }, if still { 1.0 } else { span(i.clock, 0.0, 2.2) }, i.glow);
        if let Some(d) = &i.logo {
            self.logo.duo(&paint, d, 0.0, soft(span(t, 0.05, 0.6)));
        }
        word(&paint, at + vec2(0.0, i.size.at / 2.0 + 44.0), p, t - met + 0.25, i.word * seen.max(1.0 - i.step as f32));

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

    /// How far the app has come in under the intro, from 0 to 1.
    pub fn entered(&self) -> f32 {
        self.intro.as_ref().map_or(1.0, |i| (i.out.unwrap_or(0.0) - fade) / lift)
    }

    /// The logo is in the title bar and has settled there.
    pub fn home(&self) -> bool {
        self.intro.as_ref().is_none_or(|i| self.entered() >= 1.0 && i.logo.as_ref().is_some_and(Duo::still))
    }

    /// The way out: the app sinks away, the logo comes to the middle and its tiles part.
    pub fn farewell(&mut self, ctx: &egui::Context, p: &Pal) {
        let Some(t) = &mut self.bye else { return };
        let dt = ctx.input(|s| s.unstable_dt).min(0.05);
        *t += dt;
        let t = *t;
        if t >= bye {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
        let r = ctx.viewport_rect();
        let paint = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("farewell")));
        let veil = soft(span(t, 0.0, 0.45));
        paint.rect_filled(r, 0, p.bg.gamma_multiply(veil));
        let part = span(t, 0.85, 1.5);
        lights(&paint, r, p, 3.0 + t, 1.0, 0.8 * soft(span(t, 0.0, 0.8)) * (1.0 - soft(span(t, 0.8, bye - 0.05))));

        // the tiles go on circling while they part
        let d = self.exit.get_or_insert_with(|| Duo::new(shell::mark_at(r), shell::logo, 0.0));
        d.go(r.center(), 104.0, if t < 0.75 { 1.0 } else { 1.7 }, dt, 8.5);
        self.logo.duo(&paint, d, 2.6 * part * part, 1.0 - soft(part));
    }

    /// The last act, on top of the running app: the light fades and the logo goes to its place.
    pub fn curtain(&mut self, ctx: &egui::Context, p: &Pal) {
        let k = self.entered();
        if self.home() {
            // the title bar draws the logo from this frame on
            self.intro = None;
            return;
        }
        let Some(i) = &mut self.intro else { return };
        ctx.request_repaint();
        let r = ctx.viewport_rect();
        i.place(r, ctx.input(|s| s.unstable_dt).min(0.05), false);
        let paint = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("curtain")));
        let veil = 1.0 - soft(span(k, 0.0, 0.4));
        paint.rect_filled(r, 0, p.bg.gamma_multiply(veil));
        lights(&paint, r, p, i.clock, span(i.clock, 0.0, 2.2), i.glow * (1.0 - soft(k)));

        if let Some(d) = &i.logo {
            self.logo.duo(&paint, d, 0.0, 1.0);
        }
        let from = pos2(r.center().x, i.y.at);
        word(&paint, from + vec2(0.0, i.size.at / 2.0 + 44.0), p, 9.0, i.word * (1.0 - soft(span(k, 0.0, 0.22))));
    }
}
