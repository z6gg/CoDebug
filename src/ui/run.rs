use eframe::egui::{self, Frame, Key, Label, RichText, ScrollArea, Ui};
use egui_phosphor::regular as ic;

use super::App;
use super::glow::ring;
use super::motion::{flow, swap};
use super::parts::{Look, btn_on, field, say, shimmer, spinner};
use super::theme::{Pal, mono, reg};
use crate::core::Do;
use crate::proc;

impl App {
    pub fn run_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let Some(dir) = self.folder() else { return self.need_folder(ui, p) };
        Frame::new().inner_margin(egui::Margin::symmetric(24, 18)).show(ui, |ui| {
            let over = self.run.as_ref().map(|j| j.over());
            let busy = over == Some(None);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 178.0;
                let r = field(ui, p, "cmd", &mut self.cmd, "A command to run in the project folder, like npm run dev", w);
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let ready = !busy && !self.cmd.trim().is_empty();
                if (btn_on(ui, p, Look::Main, ic::PLAY, "Run", ready).clicked() || enter) && ready {
                    let c = self.cmd.trim().to_owned();
                    self.cfg.cmds.retain(|x| *x != c);
                    self.cfg.cmds.insert(0, c.clone());
                    self.cfg.cmds.truncate(8);
                    self.run = Some(proc::job(self.rt.handle(), &c, proc::shell(&c, &dir), self.wake.clone()));
                }
                if btn_on(ui, p, Look::Plain, ic::STOP, "Stop", busy).clicked()
                    && let Some(j) = &self.run
                {
                    j.stop();
                }
            });
            if self.cfg.cmds.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    say(ui, "Recent", reg(13.0), p.faint);
                    for c in self.cfg.cmds.clone().iter().skip(1).take(4) {
                        let short: String = c.chars().take(34).collect();
                        if ui.link(RichText::new(short).font(mono(12.5)).color(p.muted)).clicked() {
                            self.cmd = c.clone();
                        }
                    }
                });
            }
            ui.add_space(4.0);
            let foot = 56.0;
            let res = Frame::new().fill(p.panel).corner_radius(12).inner_margin(16).show(ui, |ui| {
                let size = ui.available_size() - egui::vec2(0.0, foot);
                ui.set_min_size(size);
                ui.set_max_height(size.y);
                let Some(j) = &self.run else {
                    ui.centered_and_justified(|ui| say(ui, "Output shows up here", reg(14.0), p.faint));
                    return;
                };
                let o = j.out.lock().unwrap();
                let tall = ui.text_style_height(&egui::TextStyle::Monospace);
                ui.spacing_mut().item_spacing.y = 2.0;
                ScrollArea::both().auto_shrink(false).stick_to_bottom(true).show_rows(ui, tall, o.lines.len(), |ui, range| {
                    for l in &o.lines[range] {
                        ui.add(
                            Label::new(RichText::new(if l.is_empty() { " " } else { l }).font(mono(13.0)).color(p.text)).extend(),
                        );
                    }
                });
            });
            // the light goes around it for as long as the command runs
            ring(ui, p, res.response.rect, 12.0, 0.7 * flow(ui, egui::Id::unique("run-busy"), busy, 0.5));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let live = self.live();
                let have = live && over.is_some();
                let mut send = None;
                if btn_on(ui, p, Look::Plain, ic::CODE_SIMPLE, "Send output to my agent", have).clicked() {
                    send = Some(true);
                }
                if btn_on(ui, p, Look::Plain, ic::USER, "Send output to friend", have).clicked() {
                    send = Some(false);
                }
                if let (Some(mine), Some(j)) = (send, &self.run) {
                    let o = j.out.lock().unwrap();
                    let from = o.lines.len().saturating_sub(120);
                    let t = format!("Output of `{}`:\n```\n{}\n```", j.title, o.lines[from..].join("\n"));
                    drop(o);
                    self.line().act(if mine { Do::Tell(t) } else { Do::Chat(t) });
                    self.tell("Sent", now);
                }
                swap(ui, egui::Id::unique("run-word"), over, 6.0, p.still, |ui| match over {
                    Some(None) => {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(20.0, 38.0), egui::Sense::hover());
                        spinner(ui, r.center(), 7.0, p.you, self.cfg.still);
                        shimmer(ui, p, "Running", reg(13.0), 200.0);
                    }
                    Some(Some(0)) => {
                        say(ui, "Finished", reg(13.0), p.ok);
                    }
                    Some(Some(n)) => {
                        say(ui, &format!("Stopped with code {n}"), reg(13.0), p.bad);
                    }
                    None if !live => {
                        say(ui, "Sending needs a running session", reg(13.0), p.faint);
                    }
                    None => {}
                });
            });
        });
    }
}
