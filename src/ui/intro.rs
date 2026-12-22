//! The start animation. Soft light in your colour and your friend's fades in, the two
//! tiles of the logo slide together, and the app comes in under it.

use std::f32::consts::TAU;

use eframe::egui::{
    self, Align2, Color32, ColorImage, Id, Key, LayerId, Mesh, Order, Painter, Pos2, Rect, Shape, TextureHandle, Ui, Vec2, pos2,
    vec2,
};

use super::motion::{Glider, bump, leap};
use super::parts::mix;
use super::theme::{Pal, bold, hex};
use super::{App, shell};

/// When the two tiles meet, and when the name is written, in seconds.
const met: f32 = 1.35;
const told: f32 = 2.3;
/// The page fades for a moment, then the app comes in.
const fade: f32 = 0.2;
const lift: f32 = 1.5;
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
    // where the logo is, how big, and how present the name and the colours are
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
        let (y, size, word, glow) = match self.step {
            0 if !self.full || self.t < told => (r.center().y - 34.0, 148.0, 1.0, 1.0),
            0 => (r.center().y - 138.0, 124.0, 1.0, 1.0),
            5 => (r.top() + 104.0 + lower(r) * 0.7, 76.0, 0.0, 0.85),
            _ => (r.top() + 74.0 + lower(r) - 6.0, 52.0, 0.0, 0.5),
        };
        self.y.go(y, dt, still);
        self.size.go(size, dt, still);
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

/// The logo as textures. Each picture is kept in halving sizes, so it stays clean when small.
pub struct Logo {
    whole: Vec<TextureHandle>,
    you: Vec<TextureHandle>,
    friend: Vec<TextureHandle>,
    small: Vec<TextureHandle>,
}

impl Logo {
    pub fn new(ctx: &egui::Context) -> Self {
        let load = |name: &str, png: &[u8]| {
            let i = eframe::icon_data::from_png_bytes(png).expect("a png of our own");
            let mut pic = ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
            let mut all = vec![];
            loop {
                let next = (pic.resolution()[0] >= 32).then(|| halve(&pic));
                all.push(ctx.load_texture(name, pic, egui::TextureOptions::LINEAR));
                match next {
                    Some(n) => pic = n,
                    None => return all,
                }
            }
        };
        Self {
            whole: load("logo", include_bytes!("../../assets/logo.png")),
            you: load("logo-you", include_bytes!("../../assets/logo-you.png")),
            friend: load("logo-friend", include_bytes!("../../assets/logo-friend.png")),
            small: load("logo-small", include_bytes!("../../assets/logo-small.png")),
        }
    }

    pub fn draw(&self, paint: &Painter, at: Pos2, size: f32, k: f32) {
        // the marks inside the tiles turn to dust when tiny, so they go
        let (r, marks) = (Rect::from_center_size(at, Vec2::splat(size)), soft(span(size, 26.0, 44.0)));
        if marks < 1.0 {
            put(paint, &self.small, r, k);
        }
        if marks > 0.0 {
            put(paint, &self.whole, r, k * marks);
        }
    }

    /// The two tiles on their way to each other: `t` is 0 when apart and 1 when they have met.
    fn join(&self, paint: &Painter, at: Pos2, size: f32, t: f32) {
        let k = soft(t / 0.45);
        let far = vec2(0.62, 0.62) * size * (1.0 - glide(t));
        self.tiles(paint, at, size, far, k, soft((t - 0.93) / 0.07));
    }

    /// Both tiles, `far` from where they belong. `done` turns them into the finished picture.
    fn tiles(&self, paint: &Painter, at: Pos2, size: f32, far: Vec2, k: f32, done: f32) {
        let whole = Rect::from_center_size(at, Vec2::splat(size));
        if done < 1.0 {
            let (a, b) = (whole.translate(-far), whole.translate(far));
            behind(paint, pick(&self.friend, size, paint), b, a, Color32::from_white_alpha((k * 255.0) as u8));
            put(paint, &self.you, a, k);
        }
        if done > 0.0 {
            put(paint, &self.whole, whole, done * k);
        }
    }
}

fn halve(i: &ColorImage) -> ColorImage {
    let [w, h] = i.resolution().map(|n| n / 2);
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let at = |dx: usize, dy: usize| i.pixels()[(y * 2 + dy) * i.resolution()[0] + x * 2 + dx].to_array();
            let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            let c = [0, 1, 2, 3].map(|n| (four.iter().map(|q| q[n] as u32).sum::<u32>() / 4) as u8);
            px.push(Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3]));
        }
    }
    ColorImage::new([w, h], px)
}

fn pick<'a>(set: &'a [TextureHandle], size: f32, paint: &Painter) -> &'a TextureHandle {
    let need = size * paint.pixels_per_point();
    set.iter().rev().find(|t| t.resolution()[0] as f32 >= need).unwrap_or(&set[0])
}

fn put(paint: &Painter, set: &[TextureHandle], r: Rect, k: f32) {
    let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    paint.image(pick(set, r.width(), paint).id(), r, all, Color32::from_white_alpha((k.clamp(0.0, 1.0) * 255.0) as u8));
}

/// Draws the friend's tile everywhere except inside your tile, which has a hole you would see it through.
fn behind(paint: &Painter, tex: &TextureHandle, r: Rect, you: Rect, c: Color32) {
    let mut m = Mesh::with_texture(tex.id());
    // the middle of your tile's frame, in parts of the picture
    let mid = you.min + vec2(0.324, 0.325) * you.width();
    let (half, bend) = (0.262 * you.width(), 0.15 * you.width());
    let n = 64;
    for i in 0..n {
        let w = i as f32 / n as f32 * TAU;
        let (dx, dy) = (w.cos(), w.sin());
        let corner = vec2(dx.signum(), dy.signum()) * (half - bend);
        let at = mid + corner + vec2(dx, dy) * bend;
        for q in [at, mid + (at - mid) * 14.0] {
            m.vertices.push(egui::epaint::Vertex { pos: q, uv: ((q - r.min) / r.width()).to_pos2(), color: c });
        }
    }
    for i in 0..n {
        let (a, b) = (i * 2, (i + 1) % n * 2);
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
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
        i.t += if i.full { dt } else { dt * 1.7 };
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
        // the two tiles land with a little give
        let size = i.size.at * (1.0 + 0.02 * bump(span(t, 1.0, 1.55)));
        let paint = ui.painter().clone();
        paint.rect_filled(r, 0, p.bg);
        lights(&paint, r, p, if still { 3.0 } else { i.clock }, if still { 1.0 } else { span(i.clock, 0.0, 2.2) }, i.glow);
        self.logo.join(&paint, at, size, span(t, 0.25, met));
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

    /// The way out: the app sinks away, the logo comes to the middle and its tiles part.
    pub fn farewell(&mut self, ctx: &egui::Context, p: &Pal) {
        let Some(t) = &mut self.bye else { return };
        *t += ctx.input(|s| s.unstable_dt).min(0.05);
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

        let go = span(t, 0.0, 0.7);
        let (from, to) = (shell::mark_at(r), r.center());
        let (x, y) = (leap(1.0 - (1.0 - go).powf(1.4)), leap(go));
        let at = pos2(from.x + (to.x - from.x) * x, from.y + (to.y - from.y) * y);
        let size = shell::logo + (104.0 - shell::logo) * y;
        // draws itself together for a moment before the tiles part
        let size = size * (1.0 - 0.035 * bump(span(t, 0.7, 1.0)));
        if part > 0.0 {
            let far = Vec2::splat(0.45 * size * part * part);
            self.logo.tiles(&paint, at, size, far, 1.0 - soft(part), 1.0 - span(part, 0.0, 0.15));
        } else {
            self.logo.draw(&paint, at, size, 1.0);
        }
    }

    /// The last act, on top of the running app: the light fades and the logo goes to its place.
    pub fn curtain(&mut self, ctx: &egui::Context, p: &Pal) {
        let k = self.entered();
        let Some(i) = &self.intro else { return };
        if k >= 1.0 {
            self.intro = None;
            return;
        }
        ctx.request_repaint();
        let r = ctx.viewport_rect();
        let paint = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("curtain")));
        let veil = 1.0 - soft(span(k, 0.0, 0.4));
        paint.rect_filled(r, 0, p.bg.gamma_multiply(veil));
        lights(&paint, r, p, i.clock, span(i.clock, 0.0, 2.2), i.glow * (1.0 - soft(k)));

        // across and up at different speeds, which bends the way there
        let (from, to) = (pos2(r.center().x, i.y.at), shell::mark_at(r));
        let go = span(k, 0.0, 0.7);
        let (x, y) = (leap(go), leap(1.0 - (1.0 - go).powf(1.4)));
        let at = pos2(from.x + (to.x - from.x) * x, from.y + (to.y - from.y) * y);
        self.logo.draw(&paint, at, i.size.at + (shell::logo - i.size.at) * x, 1.0);
        word(&paint, from + vec2(0.0, i.size.at / 2.0 + 44.0), p, 9.0, i.word * (1.0 - soft(span(k, 0.0, 0.22))));
    }
}
