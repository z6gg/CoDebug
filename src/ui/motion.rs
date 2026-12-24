//! How things move. Whatever follows the user is a spring: it keeps its speed when it is sent
//! somewhere else halfway, and slows down into its place without swinging past it.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

use eframe::egui::emath::TSTransform;
use eframe::egui::epaint::ClippedShape;
use eframe::egui::layers::ShapeIdx;
use eframe::egui::{Color32, Context, Frame, Id, LayerId, Modal, ModalResponse, Order, Painter, Rect, Ui, UiBuilder, pos2, vec2};

use super::intro::soft;
use super::parts::mix;

#[derive(Clone, Copy)]
struct Spot {
    at: f32,
    speed: f32,
    pass: u64,
}

/// Goes on with something that moves all the time. Slower while another window is in front.
pub fn ticks(ctx: &Context, secs: f32) {
    let front = ctx.input(|i| i.viewport().focused != Some(false));
    ctx.request_repaint_after_secs(if front { secs } else { secs.max(0.1) });
}

/// Nobody has touched the app for a while, so what only decorates it can stop.
pub fn quiet(ctx: &Context) -> bool {
    let used: f64 = ctx.data(|d| d.get_temp(Id::unique("touched"))).unwrap_or(0.0);
    ctx.input(|i| i.time) - used > 20.0
}

/// One spring for `dt` seconds, held back just enough that it never bounces.
pub fn pull(at: &mut f32, speed: &mut f32, to: f32, dt: f32, stiff: f32) {
    // small steps, so it looks the same at any frame rate
    let n = (dt / 0.004).ceil().max(1.0);
    let h = dt / n;
    for _ in 0..n as u32 {
        *speed += ((to - *at) * stiff * stiff - 2.0 * stiff * *speed) * h;
        *at += *speed * h;
    }
}

/// A value on its way to `to`, about `secs` long.
pub fn hop(ctx: &Context, id: Id, to: f32, secs: f32, still: bool) -> f32 {
    hop_from(ctx, id, to, to, secs, still)
}

/// The same for what comes in: it starts at `from` when it was not there before.
pub fn hop_from(ctx: &Context, id: Id, from: f32, to: f32, secs: f32, still: bool) -> f32 {
    let pass = ctx.cumulative_pass_nr();
    let was = ctx.data(|d| d.get_temp::<Spot>(id));
    // what was off the screen for a while starts at its place
    let mut s =
        was.filter(|s| !still && pass - s.pass < 3).unwrap_or(Spot { at: if still { to } else { from }, speed: 0.0, pass });
    if s.pass != pass {
        let stiff = 5.0 / secs;
        // the frame before a start can be long ago
        let most = if s.speed == 0.0 { 1.0 / 60.0 } else { 0.05 };
        pull(&mut s.at, &mut s.speed, to, ctx.input(|i| i.stable_dt).min(most), stiff);
        let tiny = 0.002 * (1.0 + to.abs().min(50.0));
        if (to - s.at).abs() < tiny && s.speed.abs() < tiny * stiff {
            (s.at, s.speed) = (to, 0.0);
        }
        s.pass = pass;
    }
    if s.at != to {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, s));
    s.at
}

/// Follows `on` from 0 to 1 and back. For colours and presses.
pub fn flow(ui: &Ui, id: Id, on: bool, secs: f32) -> f32 {
    hop(ui.ctx(), id, on as u8 as f32, secs, false).clamp(0.0, 1.0)
}

/// Both ends of a highlight. The one in front leaves first, so it stretches on the way.
pub fn stretch(ctx: &Context, id: Id, a: f32, b: f32, still: bool) -> (f32, f32) {
    let ids = (id.with("a"), id.with("b"));
    let up = ctx.data(|d| d.get_temp::<Spot>(ids.0)).is_some_and(|s| a > s.at);
    let (slow, fast) = (0.3, 0.21);
    let (one, two) = if up { (slow, fast) } else { (fast, slow) };
    (hop(ctx, ids.0, a, one, still), hop(ctx, ids.1, b, two, still))
}

/// Comes in fast and slows down into its place. For things that fade in while they move.
pub fn land(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// From rest to rest.
pub fn leap(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t.powi(3) * (10.0 - 15.0 * t + 6.0 * t * t)
}

/// A colour that fades over when it changes.
pub fn tone(ctx: &Context, id: Id, to: Color32) -> Color32 {
    let now = ctx.input(|i| i.time);
    let (mut a, mut b, mut at) = ctx.data(|d| d.get_temp(id)).unwrap_or((to, to, now - 9.0));
    let c = mix(a, b, soft((now - at) as f32 / 0.3));
    if b != to {
        (a, b, at) = (c, to, now);
    }
    if now - at < 0.3 {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, (a, b, at)));
    c
}

pub fn next(ctx: &Context, layer: LayerId) -> ShapeIdx {
    ctx.graphics(|g| g.get(layer).map_or(ShapeIdx(0), |l| l.next_idx()))
}

fn copy(ctx: &Context, layer: LayerId, from: ShapeIdx) -> Vec<ClippedShape> {
    ctx.graphics(|g| g.get(layer).map_or(vec![], |l| l.all_entries().skip(from.0).cloned().collect()))
}

/// Paints shapes of an earlier frame again, moved and faded.
fn ghost(paint: &Painter, shapes: &[ClippedShape], k: f32, by: TSTransform) {
    let mut paint = paint.clone();
    paint.multiply_opacity(k);
    for s in shapes {
        let i = paint.add(s.shape.clone());
        paint.ctx().graphics_mut(|g| {
            g.entry(paint.layer_id()).mutate_shape(i, |n| {
                n.clip_rect = by.mul_rect(s.clip_rect);
                n.transform_after_tessellation = by * s.transform_after_tessellation;
            });
        });
    }
}

/// Draws `add` somewhere else than where it is laid out.
pub fn moved<R>(ui: &mut Ui, by: TSTransform, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (ctx, layer) = (ui.ctx().clone(), ui.layer_id());
    let from = next(&ctx, layer);
    let out = ui.scope(add).inner;
    if by != TSTransform::IDENTITY {
        let to = next(&ctx, layer);
        // after the text was put on whole pixels, or it would shake on the way
        ctx.graphics_mut(|g| g.entry(layer).transform_after_rounding_range(from, to, by));
    }
    out
}

pub fn down(y: f32) -> TSTransform {
    TSTransform::from_translation(vec2(0.0, y))
}

#[derive(Default)]
struct Swap {
    key: u64,
    pass: u64,
    at: f64,
    now: Vec<ClippedShape>,
    old: Vec<ClippedShape>,
}

/// When `key` changes, the old picture floats off while the new one comes up from `rise` below.
pub fn swap<R>(ui: &mut Ui, id: Id, key: impl Hash, rise: f32, still: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    let cell: Arc<Mutex<Swap>> = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Swap>>>(id).clone());
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    let (key, now, pass) = (h.finish(), ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let t = {
        let mut s = cell.lock().unwrap();
        if s.key != key {
            let seen = pass - s.pass < 3;
            s.old = if seen { std::mem::take(&mut s.now) } else { vec![] };
            (s.key, s.at) = (key, if seen { now } else { now - 9.0 });
        }
        s.pass = pass;
        let t = if still { 9.0 } else { (now - s.at) as f32 };
        if t < 0.18 {
            let k = soft(t / 0.18);
            ghost(ui.painter(), &s.old, 1.0 - k, down(-0.6 * rise * k));
        } else {
            s.old.clear();
        }
        t
    };
    let from = next(&ctx, ui.layer_id());
    let out = if t < 0.5 {
        ctx.request_repaint();
        moved(ui, down(rise * (1.0 - land(t / 0.5))), |ui| {
            // not before the old one is nearly gone, or their words mix
            ui.multiply_opacity(soft((t - 0.11) / 0.3));
            add(ui)
        })
    } else {
        ui.scope(add).inner
    };
    cell.lock().unwrap().now = copy(&ctx, ui.layer_id(), from);
    out
}

/// When the page came up, for `arrive`.
pub fn opened(ctx: &Context, at: f64, still: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("opened"), (at, still)));
}

/// A part of a page. The lower it sits, the later it comes in.
pub fn arrive<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (at, still): (f64, bool) = ui.data(|d| d.get_temp(Id::unique("opened"))).unwrap_or((0.0, true));
    let clip = ui.clip_rect();
    let late = ((ui.cursor().top() - clip.top()) / clip.height().max(1.0)).clamp(0.0, 1.0) * 0.4;
    let t = (ui.input(|i| i.time) - at) as f32 - late;
    if still || t > 0.5 {
        return ui.scope(add).inner;
    }
    ui.ctx().request_repaint();
    moved(ui, down(18.0 * (1.0 - land(t / 0.5))), |ui| {
        ui.multiply_opacity(soft(t / 0.35));
        add(ui)
    })
}

/// Makes room for `add` bit by bit, and closes the gap the same way when it is empty again.
pub fn grow<R>(ui: &mut Ui, id: Id, still: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    let pass = ctx.cumulative_pass_nr();
    let was: Option<(f32, u64)> = ctx.data(|d| d.get_temp(id));
    let have = was.filter(|w| pass - w.1 < 3).map_or(0.0, |w| w.0);
    let tall = hop_from(&ctx, id.with("tall"), 0.0, have, 0.28, still).max(0.0);
    let (at, wide) = (ui.cursor().min, ui.available_width());
    let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(at, vec2(wide, 4000.0))));
    if (tall - have).abs() > 0.5 {
        let part = Rect::from_min_max(pos2(at.x - 40.0, at.y - 2.0), pos2(at.x + wide + 40.0, at.y + tall));
        c.set_clip_rect(part.intersect(ui.clip_rect()));
    }
    c.multiply_opacity(if tall <= 0.0 { 0.0 } else { (tall / have.max(1.0)).min(1.0) });
    let out = add(&mut c);
    let real = c.min_rect().height();
    if (real - have).abs() > 0.1 {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, (real, pass)));
    if tall > 0.5 {
        let gap = ui.spacing().item_spacing.y;
        ui.allocate_space(vec2(wide, tall));
        // the space after it comes in with it
        ui.add_space(-gap * (1.0 - (tall / 40.0).min(1.0)));
    }
    out
}

struct Trace {
    id: Id,
    pass: u64,
    gone: Option<f64>,
    shapes: Vec<ClippedShape>,
}

type Traces = Arc<Mutex<Vec<Trace>>>;

fn traces(ctx: &Context) -> Traces {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Traces>(Id::unique("traces")).clone())
}

/// Keeps the picture of a menu or dialog, so `leftovers` can fade it out once it is closed.
pub fn remember(ctx: &Context, id: Id, layer: LayerId) {
    let t = Trace { id, pass: ctx.cumulative_pass_nr(), gone: None, shapes: copy(ctx, layer, ShapeIdx(0)) };
    let all = traces(ctx);
    let mut all = all.lock().unwrap();
    all.retain(|o| o.id != id);
    all.push(t);
}

/// What was closed since the last frame fades out. Comes after everything that can be closed.
pub fn leftovers(ctx: &Context, still: bool) {
    let (now, pass) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let paint = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("leftovers")));
    traces(ctx).lock().unwrap().retain_mut(|s| {
        if s.pass == pass {
            return true;
        }
        let t = (now - *s.gone.get_or_insert(now)) as f32 / 0.16;
        if t < 1.0 && !still {
            ghost(&paint, &s.shapes, 1.0 - soft(t), down(-5.0 * soft(t)));
            ctx.request_repaint();
        }
        t < 1.0 && !still
    });
}

/// A box over the app that comes forward out of the page.
pub fn dialog<R>(ctx: &Context, name: &str, frame: Frame, still: bool, add: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
    let id = Id::unique(name);
    let t = hop_from(ctx, id.with("come"), 0.0, 1.0, 0.34, still);
    let dim = Color32::from_black_alpha((120.0 * t.clamp(0.0, 1.0)) as u8);
    let res = Modal::new(id).backdrop_color(dim).frame(Frame::NONE).show(ctx, |ui| {
        let (mid, k) = (ui.ctx().content_rect().center(), 0.94 + 0.06 * t);
        let by = if t == 1.0 { TSTransform::IDENTITY } else { TSTransform::new(mid.to_vec2() * (1.0 - k), k) };
        moved(ui, by, |ui| {
            ui.multiply_opacity(t.clamp(0.0, 1.0));
            frame.show(ui, add).inner
        })
    });
    remember(ctx, id, res.response.layer_id);
    res
}

/// A value that picks up speed and loses it again softly. Sent somewhere else before it has
/// stopped, it goes on from the speed it has, so a path of two of them bends instead of breaking.
#[derive(Clone, Copy)]
pub struct Glider {
    pub at: f32,
    pub speed: f32,
    to: f32,
    // runs ahead, and `at` follows it, which makes the start as soft as the end
    aim: f32,
    aim_speed: f32,
}

impl Glider {
    pub fn new(at: f32) -> Self {
        Self { at, speed: 0.0, to: at, aim: at, aim_speed: 0.0 }
    }

    pub fn go(&mut self, to: f32, dt: f32, stiff: f32) {
        self.to = to;
        let n = (dt / 0.004).ceil().max(1.0);
        for _ in 0..n as u32 {
            pull(&mut self.aim, &mut self.aim_speed, to, dt / n, stiff);
            pull(&mut self.at, &mut self.speed, self.aim, dt / n, stiff);
        }
    }

    /// There, or closer than anyone could see.
    pub fn still(&self, tiny: f32) -> bool {
        (self.at - self.to).abs() < tiny && self.speed.abs() < tiny * 10.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_swings_past_its_place() {
        for f in [land as fn(f32) -> f32, leap] {
            assert!(f(0.0).abs() < 1e-5 && (f(1.0) - 1.0).abs() < 1e-5);
            let all: Vec<f32> = (0..=100).map(|i| f(i as f32 / 100.0)).collect();
            assert!(all.windows(2).all(|w| w[1] >= w[0] - 1e-5));
        }
        let mut g = Glider::new(0.0);
        let all: Vec<f32> = (0..180).map(|_| (g.go(100.0, 1.0 / 60.0, 8.0), g.at).1).collect();
        assert!(all.windows(2).all(|w| w[1] >= w[0] - 0.01) && all.iter().all(|v| *v < 100.02));
        assert!(g.still(0.1));
    }

    #[test]
    fn it_moves_on_without_a_halt() {
        let mut g = Glider::new(0.0);
        let mut slow = f32::MAX;
        for i in 0..90 {
            g.go(if i < 40 { 100.0 } else { 300.0 }, 1.0 / 60.0, 8.0);
            if (20..80).contains(&i) {
                slow = slow.min(g.speed);
            }
        }
        assert!(slow > 5.0, "{slow}");
    }
}
