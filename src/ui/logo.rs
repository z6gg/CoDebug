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

/// Both tiles on their way. They share one middle and stand on opposite sides of it. Mostly they
/// just glide along, and for a big trip they circle each other once. The tiles stay upright.
pub struct Duo {
    x: Glider,
    y: Glider,
    size: Glider,
    /// before they have met: how much of `wide` each is away from its place, yours to the left
    gap: [Glider; 2],
    wide: f32,
    loops: f32,
    /// how often each has gone round. Yours leads by a little and is the first to rest
    turn: [Glider; 2],
}

impl Duo {
    pub fn new(at: Pos2, size: f32) -> Self {
        let [x, y, size, zero] = [at.x, at.y, size, 0.0].map(Glider::new);
        Self { x, y, size, gap: [zero; 2], wide: 0.0, loops: 0.0, turn: [zero; 2] }
    }

    /// Still far from each other, for the start.
    pub fn apart(at: Pos2, size: f32, wide: f32) -> Self {
        Self { gap: [Glider::new(1.0); 2], wide, ..Self::new(at, size) }
    }

    /// Lets them circle once on the way to `to`, rolling the way they travel:
    /// with the clock to the right, against it to the left.
    pub fn spin(&mut self, to: Pos2) {
        self.loops += if to.x < self.x.at - 1.0 { -1.0 } else { 1.0 };
    }

    pub fn go(&mut self, to: Pos2, size: f32, gap: f32, dt: f32, stiff: f32) {
        self.x.go(to.x, dt, stiff);
        self.y.go(to.y, dt, stiff);
        self.size.go(size, dt, stiff);
        // the loop takes a little longer than the way, so its end can be seen in place
        for (n, k) in [0.86, 0.78].into_iter().enumerate() {
            self.gap[n].go(gap, dt, stiff * k);
            self.turn[n].go(self.loops, dt, stiff * k);
        }
    }

    pub fn still(&self) -> bool {
        [self.x, self.y, self.size].iter().all(|g| g.still(0.08)) && self.gap.iter().chain(&self.turn).all(|g| g.still(0.001))
    }

    /// Your tile and your friend's.
    pub fn tiles(&self) -> [Rect; 2] {
        let size = self.size.at;
        [0, 1].map(|n| {
            let (turn, side) = (self.turn[n], n as f32 * 2.0 - 1.0);
            // they swing out as they pick up speed and close in again as they slow down
            let k = soft(turn.speed.abs() / 1.25);
            let reach = off * size * (1.0 + 1.4 * k) + 15.0 * k;
            let d = Rot2::from_angle(turn.at * TAU) * Vec2::splat(side * reach) + vec2(side * self.wide * self.gap[n].at, 0.0);
            Rect::from_center_size(pos2(self.x.at, self.y.at) + d, Vec2::splat(tile * size))
        })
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

    /// At rest, without the marks.
    pub fn draw(&self, paint: &Painter, at: Pos2, size: f32, k: f32) {
        self.duo(paint, &Duo::new(at, size), [k; 2], 0.0);
    }

    /// On the way. `marks` is how much there is of the signs inside the tiles.
    pub fn duo(&self, paint: &Painter, d: &Duo, [k, k2]: [f32; 2], marks: f32) {
        let [you, friend] = d.tiles();
        // they turn to dust when tiny, so they go
        let mark = |r: Rect| marks * soft(span(r.width(), 16.0, 27.0));
        behind(paint, &self.tiles[1], friend, you, k2);
        behind(paint, &self.marks[1], friend, you, k2 * mark(friend));
        put(paint, &self.tiles[0], you, k);
        put(paint, &self.marks[0], you, k * mark(you));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes from one place to the other and returns how far round they went.
    fn trip(from: Pos2, to: Pos2, sizes: (f32, f32)) -> f32 {
        let mut d = Duo::new(from, sizes.0);
        d.spin(to);
        let at = |d: &Duo| {
            let mid = pos2(d.x.at, d.y.at);
            d.tiles().map(|r| (r.center() - mid).angle())
        };
        let (mut was, mut round, mut clear) = (at(&d)[0], 0.0_f32, 0);
        for _ in 0..180 {
            d.go(to, sizes.1, 0.0, 1.0 / 60.0, 7.5);
            let [you, friend] = at(&d);
            let apart = (you - friend).rem_euclid(TAU);
            assert!((apart - TAU / 2.0).abs() < 0.6, "not opposite each other: {apart}");
            let step = (you - was + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            assert!(step * round >= -0.001, "goes back");
            (was, round) = (you, round + step);
            let [a, b] = d.tiles();
            clear += !a.intersects(b) as usize;
        }
        assert!(clear > 20 && d.still());
        round / TAU
    }

    #[test]
    fn they_circle_one_middle_the_way_they_travel() {
        let (corner, mid) = (pos2(29.0, 23.0), pos2(610.0, 400.0));
        assert!((trip(corner, mid, (22.0, 104.0)) - 1.0).abs() < 0.01);
        assert!((trip(mid, corner, (148.0, 22.0)) + 1.0).abs() < 0.01);
    }

    #[test]
    fn without_a_spin_they_just_glide() {
        let mut d = Duo::apart(pos2(600.0, 400.0), 148.0, 200.0);
        for _ in 0..180 {
            d.go(pos2(600.0, 300.0), 124.0, 0.0, 1.0 / 60.0, 7.5);
            let [a, b] = d.tiles();
            assert!(a.center().x < b.center().x && a.center().y < b.center().y);
        }
        assert!(d.still());
    }
}
