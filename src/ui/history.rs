use eframe::egui::{self, Frame, ScrollArea, Ui};
use egui_phosphor::regular as ic;

use super::App;
use super::motion::arrive;
use super::parts::{self, Look, btn, say};
use super::text;
use super::theme::{Pal, bold, reg};
use crate::core::Sort;
use crate::store;

/// Short, for the end of a sidebar row: 5m, 3h, 12d.
pub fn ago(at: u64) -> String {
    match store::now().saturating_sub(at) {
        0..60 => "now".into(),
        s @ 60..3600 => format!("{}m", s / 60),
        s @ 3600..86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

impl App {
    pub fn history_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let logs = self.logs.take().unwrap_or_default();
        let mut gone = None;
        if let Some(l) = logs.get(self.log_at) {
            ScrollArea::vertical().id_salt(l.at).auto_shrink(false).show(ui, |ui| {
                Frame::new().inner_margin(egui::Margin::symmetric(24, 28)).show(ui, |ui| {
                    parts::column(ui, 760.0, |ui| {
                        ui.spacing_mut().item_spacing.y = 12.0;
                        text::line(ui, p, &l.task, p.text, 18.0);
                        ui.horizontal(|ui| {
                            let how = if l.solved { "Done" } else { "Ended" };
                            say(ui, &format!("{how} with {}", l.peer), reg(13.0), if l.solved { p.ok } else { p.muted });
                        });
                        ui.horizontal(|ui| {
                            if btn(ui, p, Look::Plain, ic::COPY, "Copy as text").clicked() {
                                ui.ctx().copy_text(l.markdown());
                                self.tell("Copied", now);
                            }
                            let armed = self.armed.as_ref().is_some_and(|(f, t)| *f == l.at.to_string() && now - t < 4.0);
                            let word = if armed { "Click again to delete" } else { "Delete" };
                            if btn(ui, p, Look::Bad, ic::TRASH, word).clicked() {
                                if armed {
                                    gone = Some(l.at);
                                } else {
                                    self.armed = Some((l.at.to_string(), now));
                                }
                            }
                        });
                        ui.add_space(8.0);
                        for (n, i) in l.items.iter().enumerate() {
                            let mut i = i.clone();
                            // it was still going when the session ended
                            if i.sort == Sort::Step {
                                i.ok = i.ok.or(Some(false));
                            }
                            arrive(ui, |ui| parts::item(ui, p, n, &i, 1.0, true));
                        }
                    });
                });
            });
        } else {
            ui.add_space(ui.available_height() * 0.36);
            ui.vertical_centered(|ui| {
                say(ui, "Pick a past session", bold(20.0), p.text);
                say(ui, "They are listed in the sidebar.", reg(14.0), p.muted);
            });
        }
        if let Some(at) = gone {
            store::forget(at);
            self.armed = None;
            self.tab = super::Tab::Session;
            return;
        }
        self.logs = Some(logs);
    }
}
