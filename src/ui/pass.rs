//! The invite: a ticket, and the code on it in the colours of the two agents.

use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Rect, Sense, Stroke, Ui, WidgetInfo, accesskit::Role, pos2, vec2};

use super::App;
use super::glow::ring;
use super::intro::soft;
use super::motion::hop_from;
use super::parts::{cut, mix};
use super::theme::{Pal, bold, med, mono, reg};
use super::tide::along;

/// Where the light that passes over a code is right now.
fn sweep(ui: &Ui, p: &Pal) -> f32 {
    if p.still {
        return -1.0;
    }
    ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    (ui.input(|i| i.time) / 5.0).fract() as f32 * 2.2 - 0.6
}

fn ink(p: &Pal, u: f32, far: f32) -> Color32 {
    let shine = soft(1.0 - (far * 5.0).abs());
    if p.dark {
        mix(along(p, u), Color32::WHITE, 0.42 + 0.45 * shine)
    } else {
        mix(along(p, u), Color32::BLACK, 0.34 - 0.2 * shine)
    }
}

/// A short code, big enough to read out loud. `k` is how much of it is written.
fn big(ui: &Ui, p: &Pal, r: Rect, code: &str, k: f32) {
    let paint = ui.painter();
    let n = code.len() as f32;
    let step = (r.width() / n).min(23.0);
    let left = r.center().x - step * n / 2.0;
    let t = sweep(ui, p);
    for (i, c) in code.chars().enumerate() {
        let u = (i as f32 + 0.5) / n;
        let seen = soft((k * 1.25 - u) / 0.25);
        let c_ink = if c == '-' { p.faint } else { ink(p, u, u - t) };
        let at = pos2(left + step * (i as f32 + 0.5), r.center().y + 8.0 * (1.0 - seen));
        paint.text(at, Align2::CENTER_CENTER, c, mono(step * 1.42), c_ink.gamma_multiply(seen));
    }
}

/// A code in groups of four, with the colours running through it. `k` is how much of it is written.
/// A light passes over it now and then.
pub fn lit(ui: &Ui, p: &Pal, r: Rect, code: &str, size: f32, k: f32) {
    let paint = ui.painter().with_clip_rect(ui.clip_rect());
    let one = paint.layout_no_wrap("0".into(), mono(size), p.text).size();
    let (gap, high) = (one.x * 0.9, one.y * 1.5);
    let group = 4.0 * one.x + gap;
    let fits = (((r.width() + gap) / group) as usize).max(1);
    let all: Vec<char> = code.chars().collect();
    let rows = all.len().div_ceil(4).div_ceil(fits);
    // on one line only when it has to be, then the middle is left out
    let most = ((r.height() / high).round() as usize).max(1);
    let all: Vec<char> = if rows > most {
        let keep = (fits * most * 4).clamp(12, all.len());
        let tail = 8.min(keep / 2);
        all[..keep - tail - 4].iter().copied().chain("····".chars()).chain(all[all.len() - tail..].iter().copied()).collect()
    } else {
        all
    };
    let rows = all.len().div_ceil(4).div_ceil(fits);
    let top = r.center().y - high * rows as f32 / 2.0 + high / 2.0;
    let wide = fits as f32 * group - gap;
    let t = sweep(ui, p);
    for (n, c) in all.iter().enumerate() {
        let (g, i) = (n / 4, n % 4);
        let (row, col) = (g / fits, g % fits);
        let x = col as f32 * group + i as f32 * one.x;
        let u = x / wide;
        let seen = soft((k * 1.25 - n as f32 / all.len() as f32) / 0.25);
        if seen <= 0.0 {
            continue;
        }
        let at = pos2(r.left() + x, top + row as f32 * high + 5.0 * (1.0 - seen));
        paint.text(at, Align2::LEFT_CENTER, c, mono(size), ink(p, u, u + row as f32 * 0.08 - t).gamma_multiply(seen));
    }
}

impl App {
    /// The ticket. Returns true when it was clicked, which copies the code.
    pub fn ticket(&mut self, ui: &mut Ui, p: &Pal, code: &str, wide: f32, now: f64) -> bool {
        let (task, far) = {
            let s = self.core.state.lock().unwrap();
            (s.task.clone(), s.role == crate::core::Role::Lead)
        };
        // the long one only comes when the internet relay is out of reach
        let short = code.len() < 24;
        let (r, res) = ui.allocate_exact_size(vec2(wide, if short { 190.0 } else { 232.0 }), Sense::click());
        res.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Invite code, click to copy"));
        let k = hop_from(ui.ctx(), Id::unique(("code", code)), 0.0, 1.0, 1.1, p.still).clamp(0.0, 1.0);
        let paint = ui.painter().clone();
        // the waves behind it shine through
        paint.rect_filled(r, 20, p.panel.gamma_multiply(0.72));
        paint.rect_stroke(r, 20, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);

        let left = r.left() + 26.0;
        self.logo.draw(&paint, pos2(left + 12.0, r.top() + 34.0), 26.0, 1.0);
        let x = left + 38.0;
        let head = if far { "Let my agent help you" } else { "Come work with me" };
        paint.text(
            pos2(x, r.top() + 25.0),
            Align2::LEFT_CENTER,
            format!("{} invites you", self.cfg.name.trim()),
            bold(15.5),
            p.text,
        );
        paint.text(pos2(x, r.top() + 45.0), Align2::LEFT_CENTER, head, reg(12.5), p.muted);
        cut(&paint, pos2(left, r.top() + 76.0), r.width() - 52.0, &task, med(14.0), p.text);

        let y = r.top() + 102.0;
        let mut x = left;
        while x < r.right() - 26.0 {
            paint.line_segment([pos2(x, y), pos2(x + 6.0, y)], Stroke::new(1.0, p.muted.gamma_multiply(0.45)));
            x += 12.0;
        }
        let spot = Rect::from_min_max(pos2(left, y + 12.0), pos2(r.right() - 26.0, r.bottom() - 14.0));
        if short {
            big(ui, p, spot, code, k);
        } else {
            lit(ui, p, spot, code, 15.0, k);
        }

        let flash = (1.0 - (now - self.copied) as f32 / 1.2).clamp(0.0, 1.0);
        ring(ui, p, r, 20.0, 0.55 * k + 0.6 * soft(flash));
        res.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
}
