//! The invite: a ticket with waves in it, and the code in the colours of the two agents.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};

use super::App;
use super::glow::ring;
use super::intro::soft;
use super::motion::hop_from;
use super::parts::{cut, mix};
use super::theme::{Pal, bold, med, mono, reg};
use super::tide::{along, glowing};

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
    let t = if p.still { -1.0 } else { (ui.input(|i| i.time) / 5.0).fract() as f32 * 2.2 - 0.6 };
    for (n, c) in all.iter().enumerate() {
        let (g, i) = (n / 4, n % 4);
        let (row, col) = (g / fits, g % fits);
        let x = col as f32 * group + i as f32 * one.x;
        let u = x / wide;
        let seen = soft((k * 1.25 - n as f32 / all.len() as f32) / 0.25);
        if seen <= 0.0 {
            continue;
        }
        let base = along(glowing, u);
        let shine = (1.0 - ((u + row as f32 * 0.08 - t) * 5.0).abs()).max(0.0);
        let ink = if p.dark {
            mix(base, Color32::WHITE, 0.42 + 0.45 * soft(shine))
        } else {
            mix(base, Color32::BLACK, 0.34 - 0.2 * soft(shine))
        };
        let at = pos2(r.left() + x, top + row as f32 * high + 5.0 * (1.0 - seen));
        paint.text(at, Align2::LEFT_CENTER, c, mono(size), ink.gamma_multiply(seen));
    }
    if !p.still {
        ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    }
}

impl App {
    /// The ticket. Returns true when it was clicked, which copies the code.
    pub fn ticket(&mut self, ui: &mut Ui, p: &Pal, code: &str, wide: f32, now: f64) -> bool {
        let (task, far) = {
            let s = self.core.state.lock().unwrap();
            (s.task.clone(), s.role == crate::core::Role::Lead)
        };
        let (r, res) = ui.allocate_exact_size(vec2(wide, 232.0), Sense::click());
        res.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Invite code, click to copy"));
        let k = hop_from(ui.ctx(), Id::unique(("code", code)), 0.0, 1.0, 1.1, p.still).clamp(0.0, 1.0);
        let paint = ui.painter().clone();
        paint.rect_filled(r, 20, p.panel);
        self.wave.go(ui.ctx(), (0.62, if p.dark { 0.75 } else { 0.55 }), p.still);
        self.wave.draw(&paint, r, 20.0, p);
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

        // where a ticket would be torn off
        let y = r.top() + 102.0;
        let mut x = r.left() + 22.0;
        while x < r.right() - 22.0 {
            paint.line_segment([pos2(x, y), pos2(x + 6.0, y)], Stroke::new(1.0, p.muted.gamma_multiply(0.45)));
            x += 12.0;
        }
        for x in [r.left(), r.right()] {
            let side = if x == r.left() { x..=x + 12.0 } else { x - 12.0..=x };
            let half = paint.with_clip_rect(
                Rect::from_x_y_ranges(x - 1.0..=x + 1.0, y - 12.0..=y + 12.0)
                    .union(Rect::from_x_y_ranges(side, y - 12.0..=y + 12.0)),
            );
            half.add(Shape::circle_filled(pos2(x, y), 9.0, p.bg));
            half.circle_stroke(pos2(x, y), 9.0, Stroke::new(1.0, p.line));
        }
        let spot = Rect::from_min_max(pos2(left, y + 12.0), pos2(r.right() - 26.0, r.bottom() - 14.0));
        lit(ui, p, spot, code, 15.0, k);

        let flash = (1.0 - (now - self.copied) as f32 / 1.2).clamp(0.0, 1.0);
        ring(ui, p, r, 20.0, 0.55 * k + 0.6 * soft(flash));
        res.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
}
