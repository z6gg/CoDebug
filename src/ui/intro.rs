//! The start animation. Soft light in your colour and your friend's fades in, the two tiles of
//! the logo slide together, and circle each other once on the way to their place in the app.
//! The very first start takes its time and tells who the two are.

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
/// The first start: your tile, your friend's, both together, the name, and on to the setup.
const acts: [f32; 5] = [0.35, 1.75, 3.5, 4.5, 6.9];
/// The page fades for a moment, then the app comes in.
const fade: f32 = 0.2;
const lift: f32 = 1.5;
/// How fast the logo travels.
const pace: f32 = 7.5;
/// How long closing takes.
const bye: f32 = 1.95;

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
    /// on its way into the app
    off: bool,
    logo: Option<Duo>,
    // where the logo belongs on this page and how big, which the name follows,
    // and how present the name and the colours are
    y: Glider,
    size: Glider,
    word: f32,
    glow: f32,
    /// how much there is of each tile, of each light, and of the bloom when the tiles meet
    seen: [f32; 2],
    lit: [f32; 3],
    bloom: f32,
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
            off: false,
            logo: None,
            y: Glider::new(f32::NAN),
            size: Glider::new(f32::NAN),
            word: 1.0,
            glow: 1.0,
            seen: [0.0; 2],
            lit: [0.0; 3],
            bloom: 0.0,
        }
    }

    /// When the opening is over and the next thing may come.
    fn told(&self) -> f32 {
        if self.full { acts[4] } else { told }
    }

    /// Straight to the first question, for running the setup again.
    pub fn setup() -> Self {
        Self { t: 9.0, clock: 9.0, step: 1, word: 0.0, seen: [1.0; 2], lit: [1.0; 3], ..Self::new(true) }
    }

    pub fn go(&mut self, step: usize) {
        self.dir = if step > self.step { 1.0 } else { -1.0 };
        (self.step, self.step_t) = (step, 0.0);
    }

    pub fn leave(&mut self) {
        self.out.get_or_insert(0.0);
    }

    fn place(&mut self, r: Rect, dt: f32, still: bool) {
        let mid = r.center().y;
        let film = self.full && self.step == 0;
        let (y, size, word, glow) = match self.step {
            0 if film && self.t < acts[2] => (mid - 24.0, 250.0, 1.0, 1.0),
            0 if film && self.t < acts[4] - 1.15 => (mid - 34.0, 168.0, 1.0, 1.0),
            0 if film => (mid - 138.0, 124.0, 1.0, 1.0),
            0 => (mid - 34.0, 148.0, 1.0, 1.0),
            5 => (r.top() + 104.0 + lower(r) * 0.7, 76.0, 0.0, 0.85),
            _ => (r.top() + 74.0 + lower(r) - 6.0, 52.0, 0.0, 0.5),
        };
        if still || self.y.at.is_nan() {
            (self.y, self.size) = (Glider::new(y), Glider::new(size));
        }
        let stiff = if film && self.out.is_none() { pace * 0.72 } else { pace };
        self.y.go(y, dt, stiff);
        self.size.go(size, dt, stiff);
        let at = pos2(r.center().x, y);
        if still {
            self.logo = Some(Duo::new(at, size));
        }
        let first = self.t < 1.0;
        // the setup that is run again takes the logo out of the title bar
        let logo = self.logo.get_or_insert_with(|| match first {
            true => Duo::apart(at, size, if film { (r.width() * 0.2).min(300.0) } else { 210.0 }),
            false => Duo::new(shell::mark_at(r), shell::logo),
        });
        // they lean towards each other for a while before they go
        let gap = if film && self.t < acts[2] { 1.0 - 0.14 * self.t / acts[2] } else { 0.0 };
        match self.out {
            Some(_) => {
                // the only spin of the start: from here to its place in the app
                if !self.off {
                    self.off = true;
                    logo.spin(shell::mark_at(r));
                }
                logo.go(shell::mark_at(r), shell::logo, 0.0, dt, stiff)
            }
            None => logo.go(at, size, gap, dt, stiff),
        }
        let dt = if still { 9.0 } else { dt };
        let near = |speed: f32| 1.0 - (-dt * speed).exp();
        self.word += (word - self.word) * near(6.5);
        self.glow += (glow - self.glow) * near(1.4);
        for (n, s) in self.seen.iter_mut().enumerate() {
            let from = if film { acts[n] } else { 0.05 };
            *s += (((self.t > from) as u8 as f32) - *s) * near(if film { 2.6 } else { 7.0 });
        }
        for (n, l) in self.lit.iter_mut().enumerate() {
            if !film || self.t > acts[n] - 0.3 {
                *l = (*l + dt / 2.2).min(1.0);
            }
        }
        let flash = film && self.t > acts[2] + 0.5 && self.t < acts[3] + 0.3;
        self.bloom += (flash as u8 as f32 - self.bloom) * near(if flash { 4.0 } else { 1.6 });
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
fn lights(paint: &Painter, r: Rect, p: &Pal, time: f32, come: [f32; 3], k: f32) {
    const all: [(f32, f32, f32, f32, u32, u32); 3] = [
        (0.02, 1.02, 0.62, 0.62, 0xff8a3c, 0xd0266a),
        (0.98, -0.02, 0.62, 0.62, 0x4a86ff, 0x4b2bd8),
        (0.50, 1.16, 0.46, 0.40, 0xa03cf0, 0x5a28d0),
    ];
    let (w, h) = (r.width(), r.height());
    let mut m = Mesh::default();
    for (i, (x, y, big, lit, c, edge)) in all.into_iter().enumerate() {
        let a = time * (0.24 + i as f32 * 0.05) + i as f32 * 1.9;
        let come = come[i];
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

/// A soft round light of one colour.
fn halo(paint: &Painter, at: Pos2, size: Vec2, c: (u32, u32), k: f32, p: &Pal) {
    if k > 0.005 {
        let mut m = Mesh::default();
        blob(&mut m, at, size, (hex(c.0), hex(c.1)), k, p);
        paint.add(Shape::mesh(m));
    }
}

/// The name, one letter after the other.
fn spell(paint: &Painter, at: Pos2, p: &Pal, t: f32, k: f32) {
    let wide = |s: &str| paint.layout_no_wrap(s.to_owned(), bold(46.0), p.text).size().x;
    let name = "CoDebug";
    let left = at.x - wide(name) / 2.0;
    for (n, c) in name.char_indices() {
        let t = t - n as f32 * 0.07;
        if t > 0.0 && k > 0.01 {
            let spot = pos2(left + wide(&name[..n]) + (1.0 - glide(t / 1.1)) * 16.0, at.y + (1.0 - glide(t / 0.9)) * 18.0);
            paint.text(spot, Align2::LEFT_CENTER, c, bold(46.0), p.text.gamma_multiply(soft(t / 0.7) * k));
        }
    }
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
        if !i.full && i.t > i.told() {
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
        let (t, full, seen, over) = (i.t, i.full, 1.0 - i.out.unwrap_or(0.0) / fade, i.told());
        let at = pos2(r.center().x, i.y.at);
        let paint = ui.painter().clone();
        paint.rect_filled(r, 0, p.bg);
        lights(&paint, r, p, if still { 3.0 } else { i.clock }, if still { [1.0; 3] } else { i.lit }, i.glow);
        let film = full && i.step == 0 && !still;
        if film {
            // the waves come up when the two meet, and calm down for the setup
            let high = match t {
                _ if !self.cfg.waves || t < acts[2] + 0.4 => (0.0, 0.0),
                _ if t < acts[4] - 1.1 => (0.56, 1.2),
                _ => (0.24, 0.7),
            };
            self.tide.go(ui, high, false);
            self.tide.draw(&paint, r, 0.0, p);
            // the bars of a cinema screen, which open when the two meet
            let tall = r.height() * 0.13 * (1.0 - soft(span(t, acts[2] + 0.4, acts[3] + 0.5)));
            for top in [r.top(), r.bottom() - tall] {
                paint.rect_filled(Rect::from_min_size(pos2(r.left(), top), vec2(r.width(), tall)), 0, p.bg);
            }
        } else {
            self.tide.go(ui, (0.0, 0.0), still);
            self.tide.draw(&paint, r, 0.0, p);
        }
        if let Some(d) = &i.logo {
            let tiles = d.tiles();
            if film {
                // each brings its own light, and together they light up everything
                let alone = 1.0 - 0.75 * soft(span(t, acts[2] + 0.3, acts[3] + 0.4));
                for (n, c) in [(0xff8a3c, 0xd0266a), (0x4a86ff, 0x4b2bd8)].into_iter().enumerate() {
                    halo(
                        &paint,
                        tiles[n].center(),
                        Vec2::splat(250.0 + 20.0 * (i.clock * 1.1 + n as f32).sin()),
                        c,
                        0.42 * i.seen[n] * alone,
                        p,
                    );
                }
                halo(&paint, at, vec2(r.width() * 0.46, r.height() * 0.36), (0xf06ab0, 0x5a28d0), 0.6 * i.bloom, p);
            }
            self.logo.duo(&paint, d, i.seen);
            let gone = 1.0 - soft(span(t, acts[2] - 0.15, acts[2] + 0.35));
            for (n, s) in ["Your agent", "Your friend's agent"].into_iter().enumerate() {
                let e = t - acts[n] - 0.35;
                if film && e > 0.0 && gone > 0.0 {
                    let spot = pos2(
                        tiles[n].center().x,
                        tiles[0].bottom().max(tiles[1].bottom()) + 38.0 + (1.0 - glide(e / 0.9)) * 12.0,
                    );
                    paint.text(spot, Align2::CENTER_CENTER, s, bold(20.0), p.text.gamma_multiply(soft(e / 0.7) * gone));
                }
            }
        }
        let under = at + vec2(0.0, i.size.at / 2.0 + 44.0);
        let k = i.word * seen.max(1.0 - i.step as f32);
        if full {
            spell(&paint, under, p, t - acts[3], k);
        } else {
            word(&paint, under, p, t - met - 0.05, k);
        }

        let bar = Rect::from_min_size(r.min, vec2(r.width(), shell::tall));
        shell::window_bar(ui, p, bar);
        if full && t > over {
            self.setup_page(ui, p, now, soft(span(t, over + 0.1, over + 0.7)) * seen);
        } else {
            let rest = Rect::from_min_max(bar.left_bottom(), r.max);
            let hit = ui.interact(rest, Id::unique("intro-skip"), egui::Sense::click()).clicked();
            let key = ui.input(|s| s.key_pressed(Key::Enter) || s.key_pressed(Key::Space) || s.key_pressed(Key::Escape));
            if let Some(i) = self.intro.as_mut().filter(|_| hit || key) {
                if full {
                    i.t = over + 0.1;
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

    /// The way out: the app sinks away, the tiles circle each other to the middle, rest there and fade.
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
        lights(&paint, r, p, 3.0 + t, [1.0; 3], 0.8 * soft(span(t, 0.0, 0.8)) * (1.0 - soft(span(t, 1.1, bye - 0.05))));

        let d = self.exit.get_or_insert_with(|| {
            let mut d = Duo::new(shell::mark_at(r), shell::logo);
            d.spin(r.center());
            d
        });
        d.go(r.center(), 104.0, 0.0, dt, 7.5);
        self.logo.duo(&paint, d, [1.0 - soft(span(t, 1.5, 1.85)); 2]);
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
        lights(&paint, r, p, i.clock, i.lit, i.glow * (1.0 - soft(k)));

        if let Some(d) = &i.logo {
            self.logo.duo(&paint, d, i.seen);
        }
        let from = pos2(r.center().x, i.y.at);
        word(&paint, from + vec2(0.0, i.size.at / 2.0 + 44.0), p, 9.0, i.word * (1.0 - soft(span(k, 0.0, 0.22))));
    }
}
