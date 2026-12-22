use eframe::egui::{
    self, Align, Frame, Key, KeyboardShortcut, Layout, Modifiers, Panel, RichText, ScrollArea, Stroke, TextEdit, Ui,
};
use egui_phosphor::regular as ic;

use super::parts::{self, Look, btn, btn_on, ease, say, seg};
use super::theme::{Pal, bold, med, mono, reg};
use super::{App, Tab};
use crate::agent::{Ask, Reply};
use crate::core::{Do, Item, Mood, Phase, Sort};

impl App {
    pub fn session_page(&mut self, ui: &mut Ui, p: &Pal, now: f64) {
        let shared = self.core.state.clone();
        let (live, mood, count, cap, asks, agent) = {
            let s = shared.lock().unwrap();
            (s.phase == Phase::Live, s.mood, s.count, s.cap, s.asks.clone(), s.agent.clone())
        };
        Panel::bottom("say")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.bg).inner_margin(egui::Margin { left: 24, right: 24, top: 8, bottom: 18 }))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                if live {
                    for a in asks.iter().take(2) {
                        self.approval(ui, p, a, &agent);
                    }
                    self.banner(ui, p, mood, &agent);
                }
                self.bar(ui, p, live, mood, count, cap);
                if live {
                    self.composer(ui, p, &agent);
                }
            });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 18, bottom: 10 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.set_width(ui.available_width());
                    let st = shared.lock().unwrap();
                    if !st.task.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(620.0);
                            say(ui, &st.task, reg(13.5), p.muted);
                        });
                        ui.add_space(4.0);
                    }
                    let mut moving = false;
                    for (n, i) in st.items.iter().enumerate() {
                        let age = (now - self.born.get(n).copied().unwrap_or(0.0)) as f32;
                        let t = if self.cfg.still { 1.0 } else { ease(age / 0.32) };
                        moving |= t < 1.0;
                        parts::item(ui, p, n, i, t, self.cfg.still);
                    }
                    if !st.draft.trim().is_empty() {
                        let i = Item {
                            mine: true,
                            sort: Sort::Agent,
                            name: format!("{agent} is writing"),
                            text: st.draft.clone(),
                            id: String::new(),
                            ok: None,
                        };
                        parts::item(ui, p, usize::MAX, &i, 0.75, self.cfg.still);
                    }
                    if moving {
                        ui.ctx().request_repaint();
                    }
                });
            });
        });
    }

    fn approval(&mut self, ui: &mut Ui, p: &Pal, a: &Ask, agent: &str) {
        let t = if self.cfg.still { 1.0 } else { ui.ctx().animate_bool_with_time(egui::Id::unique(("ask", &a.id)), true, 0.25) };
        ui.scope(|ui| {
            ui.set_opacity(t.max(0.05));
            Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.you)).corner_radius(12).inner_margin(16).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ic::SHIELD_CHECK).font(reg(18.0)).color(p.you));
                    let what = a.title[..1].to_lowercase() + &a.title[1..];
                    say(ui, &format!("{agent} wants to {what}"), bold(15.0), p.text);
                });
                Frame::new().fill(p.bg).corner_radius(8).inner_margin(12).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ScrollArea::vertical().id_salt(&a.id).max_height(150.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for l in a.detail.lines() {
                            let c = match l.as_bytes().first() {
                                Some(b'+') => p.ok,
                                Some(b'-') => p.bad,
                                _ => p.text,
                            };
                            say(ui, l, mono(13.0), c);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let mut r = None;
                    if btn(ui, p, Look::Main, ic::CHECK, "Allow once").clicked() {
                        r = Some(Reply::Once);
                    }
                    if a.keep && btn(ui, p, Look::Plain, "", "Allow for this session").clicked() {
                        r = Some(Reply::Session);
                    }
                    if btn(ui, p, Look::Bad, "", "Deny").clicked() {
                        r = Some(Reply::Deny);
                    }
                    if let Some(r) = r {
                        self.core.act(Do::Answer(a.id.clone(), r));
                    }
                });
            });
        });
    }

    /// Says why nothing is happening, with the one button that gets it going again.
    fn banner(&mut self, ui: &mut Ui, p: &Pal, mood: Mood, agent: &str) {
        let (text, act, icon) = match mood {
            Mood::Limit => {
                ("The agents reached your message limit.".to_owned(), Some(("Allow 20 more", Do::More)), ic::HAND_PALM)
            }
            Mood::NeedsYou => (format!("{agent} is waiting for your answer. Type it below."), None, ic::CHAT_CIRCLE_DOTS),
            Mood::Solved => ("Solved. You can still write to your agent, or end the session.".into(), None, ic::CHECK),
            Mood::Failed => (format!("{agent} could not finish its turn."), Some(("Try again", Do::Retry)), ic::WARNING),
            _ => return,
        };
        let (fill, ink) = match mood {
            Mood::Solved => (p.ok_dim, p.ok),
            Mood::Failed => (p.bad_dim, p.bad),
            _ => (p.you_dim, p.you),
        };
        Frame::new().fill(fill).corner_radius(10).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(38.0);
                ui.label(RichText::new(icon).font(reg(18.0)).color(ink));
                ui.label(RichText::new(text).font(med(14.0)).color(p.text));
                if let Some((word, d)) = act {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn(ui, p, Look::Plain, "", word).clicked() {
                            self.core.act(d);
                        }
                    });
                }
            });
        });
    }

    fn bar(&mut self, ui: &mut Ui, p: &Pal, live: bool, mood: Mood, count: u32, cap: u32) {
        ui.horizontal(|ui| {
            ui.set_min_height(38.0);
            if !live {
                say(ui, "This session has ended. It is saved in History.", reg(14.0), p.muted);
            } else {
                say(ui, &format!("{count} of {cap} messages"), reg(13.0), p.muted);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !live {
                    if btn(ui, p, Look::Main, ic::PLUS, "New session").clicked() {
                        self.core.act(Do::Reset);
                    }
                    return;
                }
                if btn(ui, p, Look::Bad, "", "End session").clicked() {
                    self.core.act(Do::End);
                }
                if mood == Mood::Paused {
                    if btn(ui, p, Look::Main, ic::PLAY, "Resume").clicked() {
                        self.core.act(Do::Pause(false));
                    }
                } else if mood != Mood::Solved && btn(ui, p, Look::Plain, ic::PAUSE, "Pause").clicked() {
                    self.core.act(Do::Pause(true));
                }
                if btn(ui, p, Look::Quiet, ic::GIT_DIFF, "See changes").clicked() {
                    self.tab = Tab::Changes;
                }
            });
        });
    }

    fn composer(&mut self, ui: &mut Ui, p: &Pal, agent: &str) {
        let id = egui::Id::unique("words");
        let ring = if ui.memory(|m| m.has_focus(id)) { p.muted } else { p.line };
        Frame::new().fill(p.panel).stroke(Stroke::new(1.0, ring)).corner_radius(12).inner_margin(8).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(n) = seg(ui, p, "to", &["My agent", "Friend"], self.to_friend as usize) {
                    self.to_friend = n == 1;
                    ui.memory_mut(|m| m.request_focus(id));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let full = !self.words.trim().is_empty();
                    let sent = btn_on(ui, p, Look::Main, ic::PAPER_PLANE_RIGHT, "", full).on_hover_text("Send");
                    sent.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, full, "Send"));
                    let mut go = sent.clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        // grows with the text up to about five lines, going by its height in the last frame
                        let tid = id.with("tall");
                        let tall = ui.data(|d| d.get_temp(tid)).unwrap_or(38.0_f32).clamp(38.0, 128.0);
                        ScrollArea::vertical().max_height(tall).min_scrolled_height(tall).show(ui, |ui| {
                            let hint = if self.to_friend {
                                "Write to your friend".to_owned()
                            } else {
                                format!("Tell {agent} something")
                            };
                            let newline = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
                            let e = parts::edit(TextEdit::multiline(&mut self.words), p, &hint)
                                .frame(Frame::NONE.inner_margin(egui::Margin::symmetric(4, 9)));
                            let r = ui.add(e.id(id).desired_rows(1).desired_width(f32::INFINITY).return_key(newline));
                            ui.data_mut(|d| d.insert_temp(tid, r.rect.height()));
                            go |= r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
                        });
                    });
                    if go && full {
                        let t = std::mem::take(&mut self.words).trim().to_owned();
                        self.core.act(if self.to_friend { Do::Chat(t) } else { Do::Tell(t) });
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                });
            });
        });
    }
}
