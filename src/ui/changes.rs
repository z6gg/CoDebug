use eframe::egui::{self, Align, Align2, CursorIcon, Frame, Layout, Panel, RichText, ScrollArea, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ic;

use super::App;
use super::motion::{arrive, flow, stretch, swap};
use super::parts::{Look, btn, say};
use super::theme::{Pal, bold, mono, reg};
use crate::core::Do;
use crate::snap::Change;

impl App {
    pub fn changes_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        if self.folder().is_none() {
            return self.need_folder(ui, p);
        }
        if self.whole() {
            ui.add_space(ui.available_height() * 0.36);
            ui.vertical_centered(|ui| {
                arrive(ui, |ui| say(ui, "Your agent has the whole PC", bold(20.0), p.text));
                say(ui, "Changes are only tracked in a project folder. Choose one where you write the task.", reg(14.0), p.muted);
            });
            return;
        }
        self.refresh_changes(now);
        ui.ctx().request_repaint_after_secs(2.1);
        let all = self.changes.clone();
        let all = all.lock().unwrap();
        if all.is_empty() {
            ui.add_space(ui.available_height() * 0.36);
            ui.vertical_centered(|ui| {
                arrive(ui, |ui| say(ui, "Nothing has changed", bold(20.0), p.text));
                say(ui, "Files your agent edits during a session show up here, and you can undo each one.", reg(14.0), p.muted);
            });
            return;
        }
        self.pick = self.pick.min(all.len() - 1);
        Panel::left("changed")
            .default_size(270.0)
            .size_range(190.0..=460.0)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(egui::Margin { left: 12, right: 8, top: 16, bottom: 8 }))
            .show(ui, |ui| {
                say(ui, "Changed this session", bold(15.0), p.text);
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let (under, top) = (ui.painter().add(egui::Shape::Noop), ui.min_rect().top());
                    for (n, c) in all.iter().enumerate() {
                        let r = arrive(ui, |ui| self.change_row(ui, p, n, c));
                        if n == self.pick {
                            let (a, b) =
                                stretch(ui.ctx(), egui::Id::unique("change-mark"), r.top() - top, r.bottom() - top, p.still);
                            let mark = egui::Rect::from_x_y_ranges(r.x_range(), top + a..=top + b);
                            ui.painter().set(under, egui::epaint::RectShape::filled(mark, 8, p.raised));
                        }
                    }
                });
            });
        egui::CentralPanel::no_frame().frame(Frame::new().inner_margin(16)).show(ui, |ui| {
            let c = &all[self.pick];
            swap(ui, egui::Id::unique("diff"), &c.path, 12.0, p.still, |ui| self.change_view(ui, p, c, now));
        });
    }

    fn change_row(&mut self, ui: &mut Ui, p: &Pal, n: usize, c: &Change) -> egui::Rect {
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        let on = self.pick == n;
        res.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::ListItem, true, on, &c.path));
        let hot = flow(ui, res.id, !on && res.hovered(), 0.16);
        ui.painter().rect_filled(r, 8, p.raised.gamma_multiply(hot * 0.6));
        let y = r.center().y;
        let del = ui.painter().text(pos2(r.right() - 10.0, y), Align2::RIGHT_CENTER, format!("-{}", c.del), mono(12.0), p.bad);
        let add = ui.painter().text(pos2(del.left() - 8.0, y), Align2::RIGHT_CENTER, format!("+{}", c.add), mono(12.0), p.ok);
        let icon = if c.fresh {
            ic::FILE_PLUS
        } else if c.gone {
            ic::FILE_X
        } else {
            ic::FILE_CODE
        };
        ui.painter().text(pos2(r.left() + 10.0, y), Align2::LEFT_CENTER, icon, reg(16.0), p.muted);
        let clip = egui::Rect::from_min_max(pos2(r.left() + 34.0, r.top()), pos2(add.left() - 8.0, r.bottom()));
        ui.painter_at(clip).text(pos2(clip.left(), y), Align2::LEFT_CENTER, &c.path, reg(13.5), p.text);
        if res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&c.path).clicked() {
            self.pick = n;
        }
        r
    }

    fn change_view(&mut self, ui: &mut Ui, p: &Pal, c: &Change, now: f64) {
        ui.horizontal(|ui| {
            ui.set_min_height(38.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // a second click confirms, since undo throws work away
                let armed = self.armed.as_ref().is_some_and(|(f, t)| *f == c.path && now - t < 4.0);
                let word = match (armed, c.fresh) {
                    (true, true) => "Click again to delete it",
                    (true, false) => "Click again to undo",
                    (false, true) => "Delete this new file",
                    _ => "Undo this file",
                };
                if btn(ui, p, Look::Bad, ic::ARROW_COUNTER_CLOCKWISE, word).clicked() {
                    if armed {
                        let done = self.snap.lock().unwrap().as_ref().map(|(_, s)| s.undo(c));
                        self.armed = None;
                        self.diff_at = 0.0;
                        match done {
                            Some(Err(e)) => self.tell(&format!("Could not undo: {e}"), now),
                            _ => self.tell("Undone", now),
                        }
                    } else {
                        self.armed = Some((c.path.clone(), now));
                    }
                }
                if self.live() && btn(ui, p, Look::Plain, ic::PAPER_PLANE_RIGHT, "Send diff to friend").clicked() {
                    self.core.act(Do::Chat(format!("```diff\n{}```", c.patch())));
                    self.tell("Sent", now);
                }
                if !c.gone
                    && btn(ui, p, Look::Quiet, ic::PENCIL_SIMPLE, "Edit").clicked()
                    && let Some(d) = self.folder()
                {
                    self.files.show_file(d.join(&c.path));
                    self.tab = super::Tab::Files;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&c.path).font(mono(14.0)).color(p.text)).truncate());
                });
            });
        });
        Frame::new().fill(p.panel).corner_radius(10).inner_margin(egui::Margin::symmetric(0, 10)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::both().id_salt(&c.path).auto_shrink(false).show_rows(ui, 22.0, c.rows.len(), |ui, range| {
                for row in &c.rows[range] {
                    let (fill, ink) = match row.tag {
                        '+' => (p.ok_dim, p.ok),
                        '-' => (p.bad_dim, p.bad),
                        '~' => (p.raised, p.faint),
                        _ => (egui::Color32::TRANSPARENT, p.text),
                    };
                    let g = ui.painter().layout_no_wrap(
                        format!("{} {}", row.tag.to_string().replace('~', " "), row.text),
                        mono(13.0),
                        ink,
                    );
                    let w = (g.size().x + 90.0).max(ui.available_width());
                    let (r, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
                    ui.painter().rect_filled(r, 0, fill);
                    if row.tag != '~' {
                        ui.painter().text(pos2(r.left() + 48.0, r.center().y), Align2::RIGHT_CENTER, row.n, mono(12.0), p.faint);
                    }
                    ui.painter().galley(pos2(r.left() + 62.0, r.center().y - g.size().y / 2.0), g, ink);
                }
            });
        });
    }
}
