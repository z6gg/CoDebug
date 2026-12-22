use eframe::egui::{self, Align2, CursorIcon, Frame, Panel, ScrollArea, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ic;

use super::App;
use super::parts::{self, Look, btn, say};
use super::theme::{Pal, bold, med, reg};
use crate::core::Sort;
use crate::store;

fn ago(at: u64) -> String {
    let s = store::now().saturating_sub(at);
    let (n, w) = match s {
        0..60 => return "Just now".into(),
        60..3600 => (s / 60, "minute"),
        3600..86400 => (s / 3600, "hour"),
        _ => (s / 86400, "day"),
    };
    format!("{n} {w}{} ago", if n == 1 { "" } else { "s" })
}

impl App {
    pub fn history_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let logs = self.logs.take().unwrap_or_else(store::logs);
        if logs.is_empty() {
            self.logs = Some(logs);
            ui.add_space(ui.available_height() * 0.36);
            ui.vertical_centered(|ui| {
                say(ui, "No past sessions", bold(20.0), p.text);
                say(ui, "Every session is saved here on your PC when messages are exchanged.", reg(14.0), p.muted);
            });
            return;
        }
        self.log_at = self.log_at.min(logs.len() - 1);
        Panel::left("logs")
            .default_size(290.0)
            .size_range(200.0..=460.0)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(egui::Margin { left: 12, right: 8, top: 16, bottom: 8 }))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (n, l) in logs.iter().enumerate() {
                        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
                        let on = n == self.log_at;
                        res.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::ListItem, true, on, &l.task));
                        let hot = ui.ctx().animate_bool_with_time(res.id, on || res.hovered(), 0.1);
                        ui.painter().rect_filled(r, 8, p.raised.gamma_multiply(if on { 1.0 } else { hot * 0.6 }));
                        let paint = ui.painter_at(r.shrink2(vec2(12.0, 0.0)));
                        let x = r.left() + 12.0;
                        paint.text(
                            pos2(x, r.top() + 20.0),
                            Align2::LEFT_CENTER,
                            l.task.lines().next().unwrap_or_default(),
                            med(14.0),
                            p.text,
                        );
                        let sub = format!("{} with {}", ago(l.at), l.peer);
                        paint.text(
                            pos2(x, r.top() + 40.0),
                            Align2::LEFT_CENTER,
                            sub,
                            reg(12.5),
                            if l.solved { p.ok } else { p.muted },
                        );
                        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.log_at = n;
                        }
                    }
                });
            });
        let mut gone = None;
        egui::CentralPanel::no_frame().frame(Frame::new().inner_margin(16)).show(ui, |ui| {
            let l = &logs[self.log_at];
            ui.horizontal(|ui| {
                if btn(ui, p, Look::Plain, ic::COPY, "Copy as text").clicked() {
                    ui.ctx().copy_text(l.markdown());
                    self.tell("Copied", now);
                }
                let armed = self.armed.as_ref().is_some_and(|(f, t)| *f == l.at.to_string() && now - t < 4.0);
                if btn(ui, p, Look::Bad, ic::TRASH, if armed { "Click again to delete" } else { "Delete" }).clicked() {
                    if armed {
                        gone = Some(l.at);
                    } else {
                        self.armed = Some((l.at.to_string(), now));
                    }
                }
            });
            ScrollArea::vertical().id_salt(l.at).auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                say(ui, &l.task, reg(14.0), p.muted);
                for (n, i) in l.items.iter().enumerate() {
                    let mut i = i.clone();
                    // it was still going when the session ended
                    if i.sort == Sort::Step {
                        i.ok = i.ok.or(Some(false));
                    }
                    parts::item(ui, p, n, &i, 1.0, true);
                }
            });
        });
        if let Some(at) = gone {
            store::forget(at);
            self.armed = None;
            return;
        }
        self.logs = Some(logs);
    }
}
