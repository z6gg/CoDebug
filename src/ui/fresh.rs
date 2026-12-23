//! The update box, the word about it in the title bar, and what is new after an update.

use eframe::egui::{self, Frame, ScrollArea, Sense, Stroke, Ui, ViewportCommand, vec2};
use egui_phosphor::regular as ic;

use super::motion::{dialog, hop};
use super::parts::{Look, btn, say};
use super::text;
use super::theme::{Pal, bold, reg};
use super::{App, Phase};
use crate::gift::human;
use crate::update::{self, Step};

impl App {
    /// Looks for a new version at the start and every few hours.
    pub fn look_out(&mut self, ctx: &egui::Context, now: f64) {
        if !self.probe {
            return;
        }
        if self.cfg.updates && now > self.next_look {
            self.next_look = now + 6.0 * 3600.0;
            self.check_update(false);
        }
        ctx.request_repaint_after_secs((self.next_look - now).clamp(60.0, 3600.0) as f32);
        // after an update, but not for someone who just got the app
        if self.cfg.seen != update::ours && self.intro.is_none() {
            self.news = !self.cfg.seen.is_empty() || self.old_hand;
            self.cfg.seen = update::ours.into();
        }
    }

    pub fn check_update(&self, asked: bool) {
        self.rt.spawn(update::check(self.fresh.clone(), asked, self.wake.clone()));
    }

    fn get_update(&self, n: update::New) {
        self.rt.spawn(update::get(self.fresh.clone(), n, self.wake.clone()));
    }

    /// What the title bar says about it, if anything.
    pub fn fresh_word(&self) -> Option<String> {
        Some(match &*self.fresh.lock().unwrap() {
            Step::Found(_) => "Update available".into(),
            Step::Going(n, done) => format!("Updating {}%", done * 100 / n.size.max(1)),
            Step::Ready(_) => "Restart to update".into(),
            Step::Failed(_, Some(_)) => "Update failed".into(),
            _ => return None,
        })
    }

    pub fn fresh_box(&mut self, ctx: &egui::Context, p: &Pal) {
        let step = self.fresh.lock().unwrap().clone();
        let idle = matches!(self.core.state.lock().unwrap().phase, Phase::Idle | Phase::Ended);
        // comes up by itself once for each version, and never in the middle of something
        if let Step::Found(n) = &step
            && n.ver != self.cfg.later
            && idle
            && self.intro.is_none()
            && !self.news
        {
            self.fresh_open = true;
        }
        if !self.fresh_open {
            return;
        }
        let (n, done) = match &step {
            Step::Found(n) | Step::Ready(n) | Step::Failed(_, Some(n)) => (n.clone(), 0),
            Step::Going(n, done) => (n.clone(), *done),
            _ => {
                self.fresh_open = false;
                return;
            }
        };
        let frame = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(18).inner_margin(24);
        let (mut close, mut start, mut again) = (false, false, false);
        let m = dialog(ctx, "update-box", frame, p.still, |ui| {
            ui.set_width(460.0);
            let head = match &step {
                Step::Ready(_) => "The update is ready",
                Step::Going(..) => "Updating Duobug",
                Step::Failed(..) => "The update did not work",
                _ => "Update available",
            };
            say(ui, head, bold(20.0), p.text);
            say(ui, &format!("Duobug {}, you have {}", n.ver, update::ours), reg(14.0), p.muted);
            ui.add_space(4.0);
            match &step {
                Step::Going(..) => {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                    let k = done as f32 / n.size.max(1) as f32;
                    let k = hop(ui.ctx(), egui::Id::unique("update-bar"), k, 0.4, p.still).clamp(0.0, 1.0);
                    ui.painter().rect_filled(r, 3, p.raised);
                    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(r.width() * k, r.height())), 3, p.you);
                    say(ui, &format!("{} of {}. You can go on working.", human(done), human(n.size)), reg(13.0), p.muted);
                }
                Step::Ready(_) if !idle => say_more(ui, p, "Restarting ends the session. It is saved, and you can continue it afterwards."),
                Step::Ready(_) => say_more(ui, p, "Duobug closes and opens again as the new version."),
                Step::Failed(why, _) => say_more(ui, p, why),
                _ if !n.notes.is_empty() => {
                    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        list(ui, p, &n.notes);
                    });
                }
                _ => {}
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| match &step {
                Step::Going(..) => close = btn(ui, p, Look::Plain, "", "Hide").clicked(),
                Step::Ready(_) => {
                    again = btn(ui, p, Look::Main, ic::ARROW_CLOCKWISE, "Restart now").clicked();
                    close = btn(ui, p, Look::Quiet, "", "Later").clicked();
                }
                _ if update::packed() => {
                    say(ui, "It came with your package manager. Update it there.", reg(13.5), p.muted);
                    close = btn(ui, p, Look::Quiet, "", "Later").clicked();
                }
                s => {
                    let word = if matches!(s, Step::Failed(..)) { "Try again" } else { "Update now" };
                    start = btn(ui, p, Look::Main, ic::DOWNLOAD_SIMPLE, word).clicked();
                    if matches!(s, Step::Failed(..)) && btn(ui, p, Look::Plain, "", "Open the download page").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(update::page));
                    }
                    close = btn(ui, p, Look::Quiet, "", "Later").clicked();
                }
            });
        });
        if start {
            self.cfg.later = n.ver.clone();
            self.get_update(n);
        } else if again {
            self.fresh_open = false;
            self.restart = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if close || m.should_close() {
            self.cfg.later = n.ver;
            self.fresh_open = false;
        }
    }

    /// What changed in this version. Comes up after an update, and from the settings.
    pub fn news_box(&mut self, ctx: &egui::Context, p: &Pal) {
        if !self.news || self.intro.is_some() {
            return;
        }
        let frame = Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(18).inner_margin(24);
        let mut close = false;
        let m = dialog(ctx, "news-box", frame, p.still, |ui| {
            ui.set_width(520.0);
            say(ui, "What's new", bold(22.0), p.text);
            say(ui, &format!("Duobug {}", update::ours), reg(14.0), p.muted);
            ui.add_space(6.0);
            let most = (ctx.viewport_rect().height() - 260.0).clamp(160.0, 560.0);
            ScrollArea::vertical().max_height(most).show(ui, |ui| {
                ui.set_width(ui.available_width());
                list(ui, p, &update::news(update::log, ""));
            });
            ui.add_space(8.0);
            close = btn(ui, p, Look::Main, "", "Got it").clicked();
        });
        if close || m.should_close() {
            self.news = false;
        }
    }
}

fn say_more(ui: &mut Ui, p: &Pal, s: &str) {
    say(ui, s, reg(14.0), p.muted);
}

/// The few things a list of changes is made of.
fn list(ui: &mut Ui, p: &Pal, s: &str) {
    ui.spacing_mut().item_spacing.y = 7.0;
    for l in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(h) = l.strip_prefix('#') {
            ui.add_space(4.0);
            say(ui, h.trim_start_matches('#').trim(), bold(15.0), p.text);
        } else if let Some(one) = l.strip_prefix("- ") {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (r, _) = ui.allocate_exact_size(vec2(6.0, 20.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 2.5, p.you);
                ui.vertical(|ui| text::line(ui, p, one, p.text, 14.0));
            });
        } else {
            text::line(ui, p, l, p.text, 14.0);
        }
    }
}
