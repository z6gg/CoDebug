//! The logo: two tiles that go round each other on the way and come to rest one after the other.
//! They are the same two pictures at rest and in flight, so nothing changes when they settle.

use std::f32::consts::TAU;

use eframe::egui::emath::Rot2;
use eframe::egui::{self, Color32, ColorImage, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, Vec2, pos2, vec2};

use super::intro::{soft, span};
use super::motion::Glider;

/// How big a tile is and how far its middle is from the middle of the logo, in parts of the logo.
const tile: f32 = 0.617;
const off: f32 = 0.176;
/// A tile fills this much of its picture.
const part: f32 = 0.8;

/// Where one tile thinks the logo is, how big it is, and how often it has gone round.
struct Way {
    x: Glider,
    y: Glider,
    size: Glider,
    turn: Glider,
}

impl Way {
    fn new(at: Pos2, size: f32, turn: f32) -> Self {
        Self { x: Glider::new(at.x), y: Glider::new(at.y), size: Glider::new(size), turn: Glider::new(turn) }
    }

    fn go(&mut self, to: Pos2, size: f32, turn: f32, dt: f32, stiff: f32) {
        self.x.go(to.x, dt, stiff);
        self.y.go(to.y, dt, stiff);
        self.size.go(size, dt, stiff);
        self.turn.go(turn, dt, stiff);
    }

    fn still(&self) -> bool {
        self.x.still(0.08) && self.y.still(0.08) && self.size.still(0.08) && self.turn.still(0.001)
    }

    /// The tile itself. `side` is -1 for yours and 1 for your friend's.
    fn rect(&self, side: f32, far: f32) -> Rect {
        // the faster it goes round, the further out it swings
        let out = 1.0 + 0.9 * soft(self.turn.speed.abs() / 1.6) + far;
        let d = Rot2::from_angle(self.turn.at * TAU) * Vec2::splat(off * side * self.size.at * out);
        Rect::from_center_size(pos2(self.x.at, self.y.at) + d, Vec2::splat(tile * self.size.at))
    }
}

pub struct Duo {
    you: Way,
    friend: Way,
}

impl Duo {
    pub fn new(at: Pos2, size: f32, turn: f32) -> Self {
        Self { you: Way::new(at, size, turn), friend: Way::new(at, size, turn) }
    }

    /// Still far from each other, for the start.
    pub fn apart(at: Pos2, size: f32) -> Self {
        let far = vec2(170.0, -60.0);
        Self { you: Way::new(at - far, size * 0.7, -1.25), friend: Way::new(at + far, size * 0.7, -1.25) }
    }

    /// Your tile leads, your friend's follows and gets there a moment later.
    pub fn go(&mut self, to: Pos2, size: f32, turn: f32, dt: f32, stiff: f32) {
        self.you.go(to, size, turn, dt, stiff);
        self.friend.go(to, size, turn, dt, stiff * 0.84);
    }

    pub fn still(&self) -> bool {
        self.you.still() && self.friend.still()
    }
}

/// The pictures, each kept in halving sizes, so they stay clean when small.
pub struct Logo {
    tiles: [Vec<TextureHandle>; 2],
    marks: [Vec<TextureHandle>; 2],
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
            tiles: [
                load("tile-you", include_bytes!("../../assets/tile-you.png")),
                load("tile-friend", include_bytes!("../../assets/tile-friend.png")),
            ],
            marks: [
                load("mark-you", include_bytes!("../../assets/mark-you.png")),
                load("mark-friend", include_bytes!("../../assets/mark-friend.png")),
            ],
        }
    }

    /// At rest.
    pub fn draw(&self, paint: &Painter, at: Pos2, size: f32, k: f32) {
        self.duo(paint, &Duo::new(at, size, 0.0), 0.0, k);
    }

    /// On the way. `far` pushes the tiles further from each other.
    pub fn duo(&self, paint: &Painter, d: &Duo, far: f32, k: f32) {
        let (you, friend) = (d.you.rect(-1.0, far), d.friend.rect(1.0, far));
        // the marks inside the tiles turn to dust when tiny, so they go
        let mark = |r: Rect| k * soft(span(r.width(), 16.0, 27.0));
        behind(paint, &self.tiles[1], friend, you, k);
        behind(paint, &self.marks[1], friend, you, mark(friend));
        put(paint, &self.tiles[0], you, k);
        put(paint, &self.marks[0], you, mark(you));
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

/// The picture that fits the tile `r`, and where all of it goes.
fn pick<'a>(set: &'a [TextureHandle], r: Rect, paint: &Painter) -> (&'a TextureHandle, Rect) {
    let all = Rect::from_center_size(r.center(), r.size() / part);
    let need = all.width() * paint.pixels_per_point();
    (set.iter().rev().find(|t| t.resolution()[0] as f32 >= need).unwrap_or(&set[0]), all)
}

fn put(paint: &Painter, set: &[TextureHandle], r: Rect, k: f32) {
    if k > 0.0 {
        let (tex, r) = pick(set, r, paint);
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        paint.image(tex.id(), r, all, Color32::from_white_alpha((k.min(1.0) * 255.0) as u8));
    }
}

/// Draws the friend's tile everywhere except inside your tile, which has a hole you would see it
/// through. Next to your tile it is darker, that is the shadow.
fn behind(paint: &Painter, set: &[TextureHandle], r: Rect, you: Rect, k: f32) {
    if k <= 0.0 {
        return;
    }
    let (tex, r) = pick(set, r, paint);
    let mut m = Mesh::with_texture(tex.id());
    let (mid, wide) = (you.center(), you.width());
    // a line inside your tile's frame, where the friend's tile starts
    let (half, bend) = (0.4245 * wide, 0.243 * wide);
    let rings = [(0.0, 0.72), (0.0755, 0.72), (0.115, 0.9), (0.17, 1.0), (14.0, 1.0)];
    let n = 64;
    for i in 0..n {
        let w = i as f32 / n as f32 * TAU;
        let d = vec2(w.cos(), w.sin());
        let at = mid + vec2(d.x.signum(), d.y.signum()) * (half - bend) + d * bend;
        for (out, lit) in rings {
            let (q, a) = (at + d * out * wide, (k.min(1.0) * 255.0) as u8);
            let c = (a as f32 * lit) as u8;
            let color = Color32::from_rgba_premultiplied(c, c, c, a);
            m.vertices.push(egui::epaint::Vertex { pos: q, uv: ((q - r.min) / r.width()).to_pos2(), color });
        }
    }
    let all = rings.len() as u32;
    for i in 0..n {
        for j in 0..all - 1 {
            let (a, b) = (i * all + j, (i + 1) % n * all + j);
            m.add_triangle(a, a + 1, b);
            m.add_triangle(b, a + 1, b + 1);
        }
    }
    paint.add(Shape::mesh(m));
}
