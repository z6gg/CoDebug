use eframe::egui::{
    self, Align, CursorIcon, Frame, Label, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use egui_phosphor::regular as ic;

use super::parts::{Look, boxed, btn, btn_on, card, edit, field, mix, say, title};
use super::theme::{Pal, bold, med, mono, reg};
use super::{App, Relay};
use crate::agent::{Kind, Status, kinds};
use crate::core::{Do, Phase};
use crate::net;

impl App {
    pub fn home_page(&mut self, ui: &mut Ui, p: &Pal) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(egui::Margin::symmetric(40, 32)).show(ui, |ui| {
                let all = ui.available_width();
                let left = ((all - 40.0) * 0.6).clamp(420.0, 660.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 40.0;
                    ui.vertical(|ui| {
                        ui.set_width(left);
                        self.start_form(ui, p);
                    });
                    ui.vertical(|ui| {
                        ui.set_width((all - 40.0 - left).clamp(260.0, 420.0));
                        ui.spacing_mut().item_spacing.x = 8.0;
                        self.join_form(ui, p);
                        ui.add_space(8.0);
                        self.ways_card(ui, p, "Ways to connect");
                    });
                });
            });
        });
    }

    fn start_form(&mut self, ui: &mut Ui, p: &Pal) {
        ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
        title(ui, p, "Start a session");
        say(ui, "Your agent and your friend's agent share one private link and debug across both PCs.", reg(15.0), p.muted);
        if let Some(e) = self.core.state.lock().unwrap().err.clone() {
            ui.add_space(6.0);
            Frame::new().fill(p.bad_dim).corner_radius(8).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                say(ui, &e, reg(14.0), p.bad);
            });
        }
        ui.add_space(14.0);
        say(ui, "Your agent", med(14.0), p.text);
        let w = (ui.available_width() - 20.0) / 3.0;
        ui.horizontal(|ui| {
            for k in kinds {
                self.agent_card(ui, p, k, w);
            }
        });
        let k = self.cfg.kind;
        match self.agent_status(k) {
            Status::Missing => {
                if btn(ui, p, Look::Plain, ic::DOWNLOAD_SIMPLE, &format!("Install {}", k.name())).clicked() {
                    self.consent = Some(k);
                }
            }
            Status::SignIn => {
                if btn(ui, p, Look::Plain, ic::SIGN_IN, &format!("Sign in to {}", k.name())).clicked() {
                    self.sign_in(k);
                }
            }
            _ => {}
        }
        ui.add_space(14.0);
        say(ui, "Project folder", med(14.0), p.text);
        ui.horizontal(|ui| {
            let wide = ui.available_width() - 152.0;
            field(ui, p, "dir", &mut self.cfg.dir, "The app you are debugging", wide);
            if btn(ui, p, Look::Plain, ic::FOLDER, "Choose folder").clicked() {
                self.choose_folder();
            }
        });
        ui.add_space(14.0);
        say(ui, "What is broken?", med(14.0), p.text);
        let id = egui::Id::unique("task");
        boxed(ui, p, id, |ui| {
            ui.set_width(ui.available_width());
            let e =
                edit(TextEdit::multiline(&mut self.cfg.task), p, "Say what happens, on whose PC, and what should happen instead");
            ui.add(e.id(id).desired_rows(4).desired_width(f32::INFINITY));
        });
        ui.add_space(14.0);
        let why = self.missing(true);
        ui.horizontal(|ui| {
            if btn_on(ui, p, Look::Main, ic::PLAY, "Start session", why.is_none()).clicked()
                && let Some(g) = self.go()
            {
                self.core.act(Do::Host(g, self.cfg.task.trim().into()));
            }
            if let Some(w) = why {
                say(ui, w, reg(13.0), p.faint);
            }
        });
    }

    fn missing(&self, host: bool) -> Option<&'static str> {
        if self.agent_status(self.cfg.kind) != Status::Ready {
            return Some("Your agent has to be ready first");
        }
        if self.folder().is_none() {
            return Some("Choose a project folder first");
        }
        if host && self.cfg.task.trim().is_empty() {
            return Some("Describe the problem first");
        }
        None
    }

    fn agent_card(&mut self, ui: &mut Ui, p: &Pal, k: Kind, w: f32) {
        let (r, res) = ui.allocate_exact_size(vec2(w, 72.0), Sense::click());
        let on = self.cfg.kind == k;
        res.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, k.name()));
        let t = ui.ctx().animate_bool_with_time(res.id, on, 0.16);
        let hot = ui.ctx().animate_bool_with_time(res.id.with("hot"), res.hovered() || res.has_focus(), 0.12);
        let fill = mix(mix(p.panel, p.raised, hot), p.you_dim, t);
        ui.painter().rect(r, 10, fill, Stroke::new(1.0, mix(p.line, p.you, t)), StrokeKind::Inside);
        let (word, ink) = match self.agent_status(k) {
            Status::Checking => ("Checking", p.faint),
            Status::Ready => ("Ready", p.ok),
            Status::SignIn => ("Sign in needed", p.muted),
            Status::Missing => ("Not installed", p.muted),
        };
        let x = r.left() + 16.0;
        ui.painter().text(pos2(x, r.center().y - 11.0), egui::Align2::LEFT_CENTER, k.name(), bold(15.0), p.text);
        ui.painter().text(pos2(x, r.center().y + 12.0), egui::Align2::LEFT_CENTER, word, reg(13.0), ink);
        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.cfg.kind = k;
        }
    }

    fn join_form(&mut self, ui: &mut Ui, p: &Pal) {
        card(ui, p, |ui| {
            say(ui, "Join a friend", bold(17.0), p.text);
            say(ui, "Paste the invite code they sent you.", reg(14.0), p.muted);
            ui.add_space(4.0);
            let w = ui.available_width();
            field(ui, p, "code", &mut self.code_in, "cd1-", w);
            let ok = net::valid(&self.code_in);
            let why = self.missing(false);
            ui.add_space(2.0);
            if btn_on(ui, p, if ok { Look::Main } else { Look::Plain }, ic::PLUGS_CONNECTED, "Join session", ok && why.is_none())
                .clicked()
                && let Some(g) = self.go()
            {
                self.core.act(Do::Join(g, std::mem::take(&mut self.code_in)));
            }
            match why {
                _ if self.code_in.is_empty() => {}
                _ if !ok => {
                    say(ui, "That is not a whole invite code yet.", reg(13.0), p.bad);
                }
                Some(w) => {
                    say(ui, w, reg(13.0), p.faint);
                }
                None => {}
            }
        });
    }

    pub fn ways_card(&mut self, ui: &mut Ui, p: &Pal, name: &str) {
        let relay = *self.relay.lock().unwrap();
        card(ui, p, |ui| {
            say(ui, name, bold(17.0), p.text);
            ui.add_space(2.0);
            let row = |ui: &mut Ui, ok: Option<bool>, a: &str, b: &str, code: bool| {
                ui.horizontal(|ui| {
                    let (pic, c) = match ok {
                        Some(true) => (ic::CHECK, p.ok),
                        Some(false) => (ic::X, p.bad),
                        None => (ic::DOTS_THREE, p.faint),
                    };
                    ui.label(RichText::new(pic).font(reg(15.0)).color(c));
                    ui.label(RichText::new(a).font(reg(14.0)).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            Label::new(RichText::new(b).font(if code { mono(12.5) } else { reg(13.0) }).color(p.muted))
                                .truncate(),
                        );
                    });
                });
            };
            match relay {
                Relay::Checking => row(ui, None, "Internet", "Checking", false),
                Relay::Ok(ms) => row(ui, Some(true), "Internet", &format!("Relay reached in {ms} ms"), false),
                Relay::Down => row(ui, Some(false), "Internet", "Relay not reachable", false),
            }
            for (n, a) in &self.ways {
                row(ui, Some(true), n, &a.to_string(), true);
            }
            ui.add_space(4.0);
            let tip = if relay == Relay::Down {
                "Without the relay you both need the same Radmin VPN or Tailscale network, or the same Wi-Fi."
            } else {
                "All of them are tried at once and the fastest one that works is used."
            };
            say(ui, tip, reg(13.0), p.muted);
        });
    }

    pub fn wait_page(&mut self, ui: &mut Ui, p: &Pal, phase: &Phase, now: f64) {
        ui.add_space((ui.available_height() - 330.0).max(20.0) / 2.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 560.0).max(0.0) / 2.0);
            ui.vertical(|ui| {
                ui.set_width(560.0);
                match phase {
                    Phase::Inviting { code, relay } => {
                        title(ui, p, "Send this code to your friend");
                        say(ui, "They paste it into Code Debug on their PC. It lets one person in, for this session only, so send it privately.", reg(15.0), p.muted);
                        ui.add_space(12.0);
                        Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(12).inner_margin(16).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let mut job = egui::text::LayoutJob::simple(code.clone(), mono(13.0), p.friend, ui.available_width());
                            job.wrap.break_anywhere = true;
                            ui.add(Label::new(ui.painter().layout_job(job)));
                        });
                        if !relay {
                            ui.add_space(4.0);
                            say(ui, "The internet relay is not reachable from here, so your friend has to be on the same Radmin VPN, Tailscale or Wi-Fi network.", reg(14.0), p.bad);
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let fresh = now - self.copied < 1.6;
                            let (pic, word) = if fresh { (ic::CHECK, "Copied") } else { (ic::COPY, "Copy code") };
                            if btn(ui, p, Look::Main, pic, word).clicked() {
                                ui.ctx().copy_text(code.clone());
                                self.copied = now;
                                ui.ctx().request_repaint_after_secs(1.7);
                            }
                            if btn(ui, p, Look::Quiet, "", "Cancel").clicked() {
                                self.core.act(Do::Reset);
                            }
                        });
                    }
                    other => {
                        let join = *other == Phase::Joining;
                        title(ui, p, if join { "Looking for your friend's PC" } else { "Opening a private link" });
                        let hint = if join { "Trying every way there is to reach it. This can take up to a minute." } else { "This takes a few seconds." };
                        say(ui, hint, reg(15.0), p.muted);
                        ui.add_space(12.0);
                        if btn(ui, p, Look::Quiet, "", "Cancel").clicked() {
                            self.core.act(Do::Reset);
                        }
                    }
                }
            });
        });
    }
}
