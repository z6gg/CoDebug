//! Where the conversation is scrolled to. At its end it glides along with what comes in, and it only
//! ever goes up: when something below gets smaller, the room stays empty until it is needed again.

use eframe::egui::{Rect, ScrollArea, Ui, Vec2, vec2};

use super::motion::pull;

#[derive(Default)]
pub struct Chat {
    /// how far it is scrolled, and how far it can be
    pub off: f32,
    end: f32,
    speed: f32,
    /// follows the end
    stuck: bool,
    /// go there at once in the next frame
    hop: bool,
    /// what the scroll area adds around the words
    rim: f32,
    size: Vec2,
    pass: u64,
}

impl Chat {
    /// `add` gets the part of the conversation that can be seen.
    pub fn show(&mut self, ui: &mut Ui, still: bool, add: impl FnOnce(&mut Ui, Rect)) {
        let ctx = ui.ctx().clone();
        let (pass, size) = (ctx.cumulative_pass_nr(), ctx.viewport_rect().size());
        let fresh = pass - self.pass > 2;
        // a page that was just opened or a window that changes its size has nothing to glide from
        let new = fresh || size != self.size;
        let jump = std::mem::replace(&mut self.hop, new) || new || still;
        (self.pass, self.size) = (pass, size);
        self.stuck |= fresh;

        let mut area = ScrollArea::vertical().auto_shrink(false);
        let mut set = None;
        if self.stuck && (self.end - self.off).abs() > 0.6 {
            if jump {
                (self.off, self.speed) = (self.end, 0.0);
            } else {
                // the frame before a start can be long ago
                let most = if self.speed == 0.0 { 1.0 / 60.0 } else { 0.05 };
                pull(&mut self.off, &mut self.speed, self.end, ctx.input(|i| i.stable_dt).min(most), 14.0);
                if (self.end - self.off).abs() <= 0.6 {
                    (self.off, self.speed) = (self.end, 0.0);
                }
            }
            // on whole pixels, or the lines shake against each other
            let ppp = ctx.pixels_per_point();
            let at = (self.off * ppp).round() / ppp;
            area = area.vertical_scroll_offset(at);
            set = Some(at);
            ctx.request_repaint();
        }
        let mut from = 0.0;
        let out = area.show_viewport(ui, |ui, view| {
            from = view.min.y;
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui, view);
            let room = view.max.y - self.rim - ui.min_rect().height();
            if from > 0.0 && !jump && room > 0.0 {
                ui.allocate_space(vec2(1.0, room.min(view.height() * 0.5)));
            }
            ui.min_rect().height()
        });
        self.rim = out.content_size.y - out.inner;
        self.end = (out.content_size.y - out.inner_rect.height()).max(0.0);
        let at = out.state.clamped_offset().y;
        let up = at < from - 0.5;
        if up {
            self.stuck = self.end - at < 0.5;
        } else if self.end - at < 1.0 {
            self.stuck = true;
        }
        if up || set.is_none() {
            (self.off, self.speed) = (at, 0.0);
        }
        if self.stuck && (self.end - self.off).abs() > 0.6 {
            ctx.request_repaint();
            if new {
                ctx.request_discard("the conversation opens at its end");
            }
        }
    }
}
