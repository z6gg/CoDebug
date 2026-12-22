//! How things move. Whatever follows the user is a spring: it keeps its speed when it is sent
//! somewhere else halfway, and comes to rest with a small give instead of a hard stop.

use eframe::egui::{Context, Id, Ui};

use super::intro::span;

#[derive(Clone, Copy)]
struct Spot {
    at: f32,
    speed: f32,
    pass: u64,
}

/// One spring for `dt` seconds. `hold` is 1 for no bounce at all, less lets it swing past a little.
fn pull(at: &mut f32, speed: &mut f32, to: f32, dt: f32, stiff: f32, hold: f32) {
    // small steps, so it looks the same at any frame rate
    let n = (dt / 0.004).ceil().max(1.0);
    let h = dt / n;
    for _ in 0..n as u32 {
        *speed += ((to - *at) * stiff * stiff - 2.0 * hold * stiff * *speed) * h;
        *at += *speed * h;
    }
}

/// A value on its way to `to`, about `secs` long.
pub fn hop(ctx: &Context, id: Id, to: f32, secs: f32, hold: f32, still: bool) -> f32 {
    let pass = ctx.cumulative_pass_nr();
    let was = ctx.data(|d| d.get_temp::<Spot>(id));
    // what was off the screen for a while starts at its place
    let mut s = was.filter(|s| !still && pass - s.pass < 3).unwrap_or(Spot { at: to, speed: 0.0, pass });
    if s.pass != pass {
        let stiff = 5.0 / secs;
        // the frame before a start can be long ago
        let most = if s.speed == 0.0 { 1.0 / 60.0 } else { 0.05 };
        pull(&mut s.at, &mut s.speed, to, ctx.input(|i| i.stable_dt).min(most), stiff, hold);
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

/// Follows `on` from 0 to 1 and back, without a bounce. For colours and presses.
pub fn flow(ui: &Ui, id: Id, on: bool, secs: f32) -> f32 {
    hop(ui.ctx(), id, on as u8 as f32, secs, 1.0, false).clamp(0.0, 1.0)
}

/// Both ends of a highlight. The one in front leaves first, so it stretches on the way.
pub fn stretch(ctx: &Context, id: Id, a: f32, b: f32, still: bool) -> (f32, f32) {
    let ids = (id.with("a"), id.with("b"));
    let up = ctx.data(|d| d.get_temp::<Spot>(ids.0)).is_some_and(|s| a > s.at);
    let (slow, fast) = (0.3, 0.21);
    let (one, two) = if up { (slow, fast) } else { (fast, slow) };
    (hop(ctx, ids.0, a, one, 0.8, still), hop(ctx, ids.1, b, two, 0.8, still))
}

/// Comes in fast and swings past its place by a hair. For things that fade in while they move.
pub fn land(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 1.9 * t.powi(3) + 0.9 * t * t
}

/// A soft hill from 0 to 1 and back to 0.
pub fn bump(t: f32) -> f32 {
    (t.clamp(0.0, 1.0) * std::f32::consts::PI).sin().powi(2)
}

/// From rest to rest: leans back a little, goes, and settles.
pub fn leap(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t.powi(3) * (10.0 - 15.0 * t + 6.0 * t * t) - 0.025 * bump(span(t, 0.0, 0.3)) + 0.015 * bump(span(t, 0.7, 1.0))
}

/// The place of the logo, which rests and then goes on. It leans back before it leaves.
pub struct Glider {
    pub at: f32,
    speed: f32,
    to: f32,
    lean: f32,
    since: f32,
}

impl Glider {
    pub fn new(at: f32) -> Self {
        Self { at, speed: 0.0, to: at, lean: at, since: 9.0 }
    }

    pub fn go(&mut self, to: f32, dt: f32, still: bool) {
        if still || self.at.is_nan() {
            *self = Self::new(to);
        }
        if (to - self.to).abs() > 20.0 && self.speed.abs() < 4.0 {
            (self.lean, self.since) = (self.at - (to - self.at) * 0.06, 0.0);
        }
        self.to = to;
        self.since += dt;
        let aim = if self.since < 0.14 { self.lean } else { to };
        pull(&mut self.at, &mut self.speed, aim, dt, 9.0, 0.78);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_start_and_end_at_rest() {
        for f in [land as fn(f32) -> f32, leap] {
            assert!(f(0.0).abs() < 1e-5 && (f(1.0) - 1.0).abs() < 1e-5);
        }
        assert!(leap(0.01).abs() < 0.001 && (leap(0.99) - 1.0).abs() < 0.001);
        let mut g = Glider::new(0.0);
        let all: Vec<f32> = (0..120).map(|_| (g.go(100.0, 1.0 / 60.0, false), g.at).1).collect();
        let (low, high) = all.iter().fold((0f32, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!((-6.0..-1.0).contains(&low) && (100.5..104.0).contains(&high), "{low} {high}");
        assert!((all[119] - 100.0).abs() < 0.1);
    }
}
