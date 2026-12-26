//! The screen of a friend's PC, for the person whose agent works there: look at it, and use it by hand.

use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align, CursorIcon, Event, Frame, Key, Layout, Modifiers, Sense, Stroke, StrokeKind, TextureHandle, Ui, vec2,
};
use egui_phosphor::regular as ic;

use super::motion::dialog;
use super::parts::{Look, btn, nav, say, shimmer, switch};
use super::theme::{Pal, bold, med, reg};
use super::{App, pics};
use crate::core::{Do, Peer, Phase, Role};
use crate::remote::Act;

#[derive(Default)]
pub struct Watch {
    /// fills the window instead of the small box
    big: bool,
    /// our mouse and keyboard work there
    hands: bool,
    /// what we did that has not been sent yet, one goes after the other
    queue: Vec<Act>,
    pic: Arc<Mutex<Option<TextureHandle>>>,
    frame: u32,
    at: f64,
    wheel: f32,
    typed_at: f64,
}

fn keys(k: Key, m: Modifiers) -> Option<String> {
    let name = match k {
        Key::Enter => "enter",
        Key::Escape => "esc",
        Key::Tab => "tab",
        Key::Backspace => "backspace",
        Key::Delete => "delete",
        Key::Home => "home",
        Key::End => "end",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
        Key::ArrowLeft => "left",
        Key::ArrowRight => "right",
        Key::ArrowUp => "up",
        Key::ArrowDown => "down",
        // letters come as text, unless they are part of a shortcut
        k if m.ctrl || m.alt => k.name(),
        k if k.name().starts_with('F') && k.name().len() > 1 => k.name(),
        _ => return None,
    };
    let held = [(m.ctrl, "ctrl+"), (m.alt, "alt+"), (m.shift, "shift+")];
    Some(held.iter().filter(|h| h.0).map(|h| h.1).chain([name]).collect::<String>().to_lowercase())
}

impl App {
    /// Whose screen we could watch.
    fn seen(&self) -> Option<Peer> {
        let s = self.core.state.lock().unwrap();
        let on = s.role == Role::Lead && s.phase == Phase::Live;
        s.peers.iter().find(|q| on && q.up && q.screen && q.new && s.watch.is_none_or(|w| w == q.id)).cloned()
    }

    fn stop_watch(&mut self) {
        self.core.act(Do::Watch(None));
        self.watch = Watch::default();
    }

    /// The small picture next to the chat, or how to get it.
    pub fn watch_card(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let on = self.core.state.lock().unwrap().watch.is_some();
        let Some(q) = self.seen() else {
            if on {
                self.stop_watch();
            }
            return;
        };
        if !on {
            if nav(ui, p, ic::MONITOR, "Watch their screen", "", false, false).clicked() {
                self.watch = Watch { at: now, ..Default::default() };
                self.core.act(Do::Watch(Some(q.id)));
            }
            return;
        }
        self.keep_up(ui.ctx(), q.id, now);
        if self.watch.big {
            say(ui, "Their screen is open", reg(12.5), p.faint);
            return;
        }
        let res = self.screen_at(ui, p, ui.available_width(), 170.0);
        if res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Make it larger").clicked() {
            self.watch.big = true;
        }
        if btn(ui, p, Look::Quiet, ic::X, "Stop watching").clicked() {
            self.stop_watch();
        }
    }

    /// Reads new pictures, and asks again when none came for a while.
    fn keep_up(&mut self, ctx: &egui::Context, id: u32, now: f64) {
        let new = {
            let s = self.core.state.lock().unwrap();
            s.frame.clone().filter(|f| f.0 != self.watch.frame)
        };
        if let Some((n, data)) = new {
            (self.watch.frame, self.watch.at) = (n, now);
            let (pic, ctx) = (self.watch.pic.clone(), ctx.clone());
            std::thread::spawn(move || {
                let i = data_encoding::BASE64.decode(data.as_bytes()).ok().and_then(|b| pics::image(&b));
                if let Some(i) = i {
                    let t = ctx.load_texture("friend-screen", i, egui::TextureOptions::LINEAR);
                    *pic.lock().unwrap() = Some(t);
                    ctx.request_repaint();
                }
            });
        } else if now - self.watch.at > 4.0 {
            self.watch.at = now;
            self.core.act(Do::Watch(Some(id)));
        }
        ctx.request_repaint_after_secs(1.0);
        let busy = self.core.state.lock().unwrap().hand;
        // words are sent once there is a pause, so they go in one piece
        let typing = matches!(self.watch.queue.first(), Some(Act::Type { .. })) && now - self.watch.typed_at < 0.4;
        if !busy && !typing && !self.watch.queue.is_empty() {
            self.core.state.lock().unwrap().hand = true;
            let act = self.watch.queue.remove(0);
            self.core.act(Do::Act(id, act));
        }
    }

    fn screen_at(&self, ui: &mut Ui, p: &Pal, wide: f32, tall: f32) -> egui::Response {
        let pic = self.watch.pic.lock().unwrap().clone();
        let size = pic.as_ref().map_or(vec2(16.0, 9.0), |t| t.resolution_vec2());
        let k = (wide / size.x).min(tall / size.y);
        let (r, res) = ui.allocate_exact_size(size * k, Sense::click());
        res.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "Their screen"));
        ui.painter().rect_filled(r, 8, p.bg);
        match pic {
            Some(t) => egui::Image::new(&t).corner_radius(8).paint_at(ui, r),
            None => {
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(12.0)));
                shimmer(&mut c, p, "Waiting for the picture", med(13.0), r.width() - 24.0);
            }
        }
        let ink = if self.watch.hands { p.you } else { p.line };
        ui.painter().rect_stroke(r, 8, Stroke::new(1.0, ink), StrokeKind::Outside);
        res
    }

    pub fn watch_box(&mut self, ctx: &egui::Context, p: &Pal, now: f64) {
        if !self.watch.big || self.core.state.lock().unwrap().watch.is_none() {
            return;
        }
        let Some(q) = self.seen() else { return };
        let frame = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(18).inner_margin(18);
        let room = ctx.content_rect().size() - vec2(110.0, 190.0);
        let (mut small, mut stop) = (false, false);
        let m = dialog(ctx, "watch", frame, p.still, |ui| {
            let res = ui.vertical(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(room.x.min(room.y * 16.0 / 9.0), 36.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        say(ui, &format!("{}'s screen", q.name), bold(17.0), p.text);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            stop = btn(ui, p, Look::Quiet, "", "Stop watching").clicked();
                            small = btn(ui, p, Look::Plain, ic::ARROWS_IN_SIMPLE, "Smaller").clicked();
                            ui.add_space(8.0);
                            if switch(ui, p, "Use their mouse and keyboard", &mut self.watch.hands) {
                                self.watch.queue.clear();
                            }
                            ui.label(egui::RichText::new("Use it").font(med(13.5)).color(p.text));
                        });
                    },
                );
                self.screen_at(ui, p, room.x, room.y)
            });
            let word = match (self.watch.hands, self.core.state.lock().unwrap().hand) {
                (true, true) => "Doing it there. Your friend may have to allow it first",
                (true, false) => "Click and type in the picture. Your friend sees everything you do",
                _ => "You only watch",
            };
            say(ui, word, reg(13.0), p.muted);
            if self.watch.hands {
                self.use_it(ui, &res.inner, now);
            }
        });
        // while we type there, escape belongs to the other PC
        let out = m.backdrop_response.clicked() || !self.watch.hands && m.should_close();
        if stop {
            self.stop_watch();
        } else if small || out {
            (self.watch.big, self.watch.hands) = (false, false);
            self.watch.queue.clear();
        }
    }

    /// Our mouse and keyboard, in the numbers of the picture.
    fn use_it(&mut self, ui: &Ui, res: &egui::Response, now: f64) {
        let Some(size) = self.watch.pic.lock().unwrap().as_ref().map(|t| t.resolution_vec2()) else { return };
        let place = |at: egui::Pos2| {
            let v = (at - res.rect.min) / res.rect.size() * size;
            ((v.x as i32).clamp(0, size.x as i32 - 1), (v.y as i32).clamp(0, size.y as i32 - 1))
        };
        let w = &mut self.watch;
        if let Some((x, y)) = res.interact_pointer_pos().map(place) {
            let click = |button: &str, times| Act::Click { x, y, on: String::new(), button: button.into(), times };
            if res.double_clicked() {
                // the first of the two may still wait
                if matches!(w.queue.last(), Some(Act::Click { .. })) {
                    w.queue.pop();
                }
                w.queue.push(click("left", 2));
            } else if res.clicked() {
                w.queue.push(click("left", 1));
            } else if res.secondary_clicked() {
                w.queue.push(click("right", 1));
            }
        }
        if let Some((x, y)) = res.hover_pos().map(place) {
            w.wheel -= ui.input(|i| i.smooth_scroll_delta().y) / 50.0;
            let by = w.wheel.trunc() as i32;
            if by != 0 {
                w.wheel -= by as f32;
                match w.queue.last_mut() {
                    Some(Act::Scroll { by: b, .. }) => *b = (*b + by).clamp(-50, 50),
                    _ => w.queue.push(Act::Scroll { x, y, by }),
                }
            }
        }
        let press = |w: &mut Watch, k: String| match w.queue.last_mut() {
            Some(Act::Keys { keys, times }) if *keys == k && *times < 50 => *times += 1,
            _ => w.queue.push(Act::Keys { keys: k, times: 1 }),
        };
        for e in ui.input(|i| i.events.clone()) {
            match e {
                Event::Text(t) => {
                    w.typed_at = now;
                    match w.queue.last_mut() {
                        Some(Act::Type { text }) if text.len() < 2000 => *text += &t,
                        _ => w.queue.push(Act::Type { text: t }),
                    }
                }
                Event::Key { key, pressed: true, modifiers, .. } => {
                    if let Some(k) = keys(key, modifiers) {
                        press(w, k);
                    }
                }
                // these three never come as keys
                Event::Copy => press(w, "ctrl+c".into()),
                Event::Cut => press(w, "ctrl+x".into()),
                Event::Paste(t) => w.queue.push(Act::Type { text: t.chars().take(5000).collect() }),
                _ => {}
            }
        }
        // far behind, so what is left would land somewhere unexpected
        w.queue.truncate(40);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_names_of_the_other_side() {
        assert_eq!(keys(Key::S, Modifiers::CTRL).as_deref(), Some("ctrl+s"));
        assert_eq!(keys(Key::Tab, Modifiers::SHIFT).as_deref(), Some("shift+tab"));
        assert_eq!(keys(Key::F5, Modifiers::NONE).as_deref(), Some("f5"));
        assert_eq!((keys(Key::F, Modifiers::NONE), keys(Key::A, Modifiers::SHIFT)), (None, None));
    }
}
