//! Where the conversation is scrolled to. At its end it glides along with what comes in, and it only
//! ever goes up: when something below gets smaller, the room stays empty until it is needed again.
//! What opens below it, like a question from the agent, covers its end and does not push it up.

use eframe::egui::text_selection::LabelSelectionState;
use eframe::egui::{Rect, ScrollArea, Ui, Vec2, vec2};

use super::motion::pull;
use crate::core::{Item, Sort};

/// Which text it was, and the width and scale it was laid out in.
type Key = (usize, usize, u32, u32);

/// How tall everything in a conversation is, so what is off the screen only takes up its room.
#[derive(Default)]
pub struct Rows {
    known: Vec<(Key, f32)>,
    /// draws everything, to compare
    pub all: bool,
    now: bool,
}

impl Rows {
    /// Before the first one in each frame.
    pub fn begin(&mut self, ui: &Ui) {
        // a selection needs every text it goes over, or copying would leave some out
        let marked = ui.ctx().with_plugin(|s: &mut LabelSelectionState| s.has_selection());
        self.now = self.all || marked.unwrap_or(false);
    }

    pub fn show(&mut self, ui: &mut Ui, n: usize, i: &Item, add: impl FnOnce(&mut Ui)) {
        // work with details opens and closes, so it is always drawn
        if i.sort == Sort::Step && (i.ok.is_none() || !i.why.is_empty() || !i.out.is_empty()) {
            return add(ui);
        }
        let (at, wide) = (ui.cursor().min, ui.available_width());
        let key = (i.text.as_ptr() as usize, i.text.len(), wide.to_bits(), ui.ctx().pixels_per_point().to_bits());
        if let Some((_, tall)) = self.known.get(n).filter(|k| !self.now && k.0 == key) {
            let r = Rect::from_min_size(at, vec2(wide, *tall));
            if !r.expand(100.0).intersects(ui.clip_rect()) {
                ui.allocate_space(r.size());
                return;
            }
        }
        add(ui);
        if self.known.len() <= n {
            self.known.resize(n + 1, Default::default());
        }
        self.known[n] = (key, ui.min_rect().bottom() - at.y);
    }
}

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
    /// how much of the end is covered by what opened below, and since when nothing changed there
    under: f32,
    calm: f64,
    tall: f32,
    long: f32,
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
        let end = (self.end - self.under).max(0.0);
        if self.stuck && (end - self.off).abs() > 0.6 {
            if jump {
                (self.off, self.speed) = (end, 0.0);
            } else {
                // the frame before a start can be long ago
                let most = if self.speed == 0.0 { 1.0 / 60.0 } else { 0.05 };
                pull(&mut self.off, &mut self.speed, end, ctx.input(|i| i.stable_dt).min(most), 14.0);
                if (end - self.off).abs() <= 0.6 {
                    (self.off, self.speed) = (end, 0.0);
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
        let now = ctx.input(|i| i.time);
        let (less, more) = (self.tall - out.inner_rect.height(), out.inner - self.long);
        (self.tall, self.long) = (out.inner_rect.height(), out.inner);
        if new {
            self.under = 0.0;
        } else if less != 0.0 {
            (self.under, self.calm) = ((self.under + less).max(0.0), now);
        } else if more > 1.0 && now - self.calm > 0.6 {
            // something new was said, that has to be seen
            self.under = 0.0;
        }
        let at = out.state.clamped_offset().y;
        let up = at < from - 0.5;
        if up {
            self.stuck = self.end - at < 0.5;
        } else if self.end - at < 1.0 {
            self.stuck = true;
        }
        if up || self.end - at < 1.0 {
            self.under = 0.0;
        }
        if up || set.is_none() {
            (self.off, self.speed) = (at, 0.0);
            // scrolled further down by hand
            self.under = self.under.min((self.end - at).max(0.0));
        }
        let end = (self.end - self.under).max(0.0);
        if self.stuck && (end - self.off).abs() > 0.6 {
            ctx.request_repaint();
            if new {
                ctx.request_discard("the conversation opens at its end");
            }
        }
    }
}
