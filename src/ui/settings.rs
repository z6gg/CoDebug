use eframe::egui::{self, Align, Frame, Layout, ScrollArea, Ui};
use egui_phosphor::regular as ic;

use super::App;
use super::motion::arrive;
use super::parts::{Look, btn, column, field, number, say, seg, switch, title, toggle};
use super::theme::{Pal, bold, med, reg};
use crate::agent::{Status, kinds};
use crate::core::Do;
use crate::desktop;
use crate::proc;
use crate::update::{self, Step};

fn row(ui: &mut Ui, p: &Pal, name: &str, hint: &str, add: impl FnOnce(&mut Ui)) {
    arrive(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_height(50.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                add(ui);
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.add_space(if hint.is_empty() { 14.0 } else { 5.0 });
                    say(ui, name, med(14.0), p.text);
                    if !hint.is_empty() {
                        say(ui, hint, reg(13.0), p.muted);
                    }
                });
            });
        })
    });
}

fn head(ui: &mut Ui, p: &Pal, name: &str) {
    ui.add_space(18.0);
    arrive(ui, |ui| say(ui, name, bold(17.0), p.text));
}

fn flip(ui: &mut Ui, p: &Pal, name: &str, hint: &str, on: &mut bool) {
    row(ui, p, name, hint, |ui| {
        switch(ui, p, name, on);
    });
}

impl App {
    pub fn settings_page(&mut self, ui: &mut Ui, p: &Pal) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Frame::new().inner_margin(egui::Margin::symmetric(24, 32)).show(ui, |ui| {
                column(ui, 680.0, |ui| {
                    self.prefs(ui, p);
                    ui.add_space(16.0);
                    arrive(ui, |ui| self.ways_card(ui, p, "Connection"));
                    ui.horizontal_wrapped(|ui| {
                        if btn(ui, p, Look::Plain, ic::ARROW_CLOCKWISE, "Check again").clicked() {
                            self.check_net();
                        }
                        if cfg!(windows) && btn(ui, p, Look::Quiet, ic::SHIELD_CHECK, "Allow through firewall").clicked() {
                            self.open_firewall();
                        }
                    });
                    if cfg!(windows) {
                        let hint = "The firewall button is only needed if a friend on your Radmin VPN or Tailscale can't get through. Windows asks for permission.";
                        say(ui, hint, reg(13.0), p.faint);
                    }
                });
            });
        });
    }

    fn open_firewall(&self) {
        let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().replace('\'', "''");
        let s = format!(
            "Start-Process netsh -Verb RunAs -WindowStyle Hidden -ArgumentList 'advfirewall firewall add rule name=\"Duobug\" dir=in action=allow protocol=udp program=\"{exe}\" enable=yes profile=any'"
        );
        let mut c = proc::script(&s);
        proc::hide(&mut c);
        self.rt.spawn(async move { c.status().await });
    }

    fn prefs(&mut self, ui: &mut Ui, p: &Pal) {
        arrive(ui, |ui| title(ui, p, "Settings"));
        ui.add_space(6.0);
        row(ui, p, "Your name", "What your friend sees", |ui| {
            field(ui, p, "name", &mut self.cfg.name, "Your name", 220.0);
        });
        flip(ui, p, "Friends can reach you", "They see when Duobug is open here and can send you invites", &mut self.cfg.reach);
        let at = self.cfg.access as usize;
        let hint = super::home::access[at].2;
        row(ui, p, "What the agent may do", hint, |ui| {
            if let Some(n) = seg(ui, p, "access", &super::home::access.map(|a| a.1), at) {
                self.cfg.access = super::home::access[n].0;
                // the Remote tab has its own rules
                if !self.cfg.remote {
                    self.core.act(Do::Access(self.cfg.access));
                }
            }
        });
        let hint = if self.cfg.endless {
            "They only stop when they are done or need you. This can use up your plan"
        } else {
            "The agents stop and check with you after this many"
        };
        row(ui, p, "Message limit", hint, |ui| {
            toggle(ui, p, ic::INFINITY, "Unlimited", &mut self.cfg.endless);
            if !self.cfg.endless {
                number(ui, p, "Messages", &mut self.cfg.cap, 84.0);
            }
        });
        if !self.cfg.endless {
            row(ui, p, "When you let them go on", "How many more messages they get each time", |ui| {
                number(ui, p, "More messages", &mut self.cfg.more, 84.0);
            });
        }
        flip(ui, p, "Keep sessions", "Saves them on this PC, so you can read them again", &mut self.cfg.keep);
        let on = self.core.state.lock().unwrap().auto;
        row(ui, p, "Files others send you", if on { "Saved in Downloads right away" } else { "Nothing is saved without your yes" }, |ui| {
            if let Some(n) = seg(ui, p, "take-all", &["Accept all", "Ask me first"], !on as usize) {
                self.set_take(n == 0);
            }
        });
        if cfg!(windows) {
            let hint = match (self.cfg.admin, desktop::admin()) {
                (true, true) => "It is on. Files can't be dropped on the window then, the buttons for them still work",
                (true, false) => "From the next start. Windows asks you each time, and agents can then change anything",
                _ => "Agents can then install programs and change anything on this PC",
            };
            flip(ui, p, "Run as administrator", hint, &mut self.cfg.admin);
        }

        head(ui, p, "Version");
        let step = self.fresh.lock().unwrap().clone();
        let word = match &step {
            Step::Looking => "Looking for a new version".to_owned(),
            Step::Same => "This is the newest version".into(),
            Step::Found(n) => format!("Version {} is there", n.ver),
            Step::Failed(why, _) => why.clone(),
            _ => self.fresh_word().unwrap_or_else(|| "The list of changes is behind the button".into()),
        };
        row(ui, p, &format!("Duobug {}", update::ours), &word, |ui| {
            if self.fresh_word().is_some() {
                if btn(ui, p, Look::Main, ic::ARROW_CIRCLE_UP, "Update").clicked() {
                    self.fresh_open = true;
                }
            } else if btn(ui, p, Look::Plain, ic::ARROW_CLOCKWISE, "Check now").clicked() && step != Step::Looking {
                self.check_update(true);
            }
            if btn(ui, p, Look::Plain, ic::SPARKLE, "What's new").clicked() {
                self.news = true;
            }
        });
        flip(ui, p, "Look for updates", "Asks GitHub every few hours. Nothing is installed without your yes", &mut self.cfg.updates);

        head(ui, p, "Look");
        row(ui, p, "Theme", "", |ui| {
            if let Some(n) = seg(ui, p, "theme", &["Dark", "Light"], self.cfg.light as usize) {
                self.cfg.light = n == 1;
            }
        });
        row(ui, p, "Size", "Of the text and everything else", |ui| {
            if let Some(n) = seg(ui, p, "size", &["Small", "Normal", "Large"], self.cfg.zoom as usize) {
                self.cfg.zoom = n as u8;
            }
        });
        flip(ui, p, "Waves of light", "They rise when a session starts and while your agent works", &mut self.cfg.waves);
        flip(ui, p, "Start animation", "A click skips it", &mut self.cfg.intro);
        flip(ui, p, "Close animation", "Closing again while it plays closes at once", &mut self.cfg.outro);
        flip(ui, p, "Reduce motion", "Turns off nearly everything that moves", &mut self.cfg.still);

        head(ui, p, "Notifications");
        say(ui, "Only while Duobug is not the window you are in.", reg(13.0), p.muted);
        flip(ui, p, "When they need you", "Permissions, questions and the message limit", &mut self.cfg.need);
        flip(ui, p, "When your friend joins or writes", "", &mut self.cfg.friend);
        flip(ui, p, "When the work is done", "", &mut self.cfg.done);
        flip(ui, p, "Notification sound", "", &mut self.cfg.sound);
        row(ui, p, "Try it", "Sends one right now", |ui| {
            if btn(ui, p, Look::Plain, ic::BELL, "Send a test").clicked() && self.probe {
                self.notify(ui.ctx(), "This is a test", "Click it to come back to Duobug.");
            }
        });

        head(ui, p, "Agents");
        for (n, k) in kinds.into_iter().enumerate() {
            let st = self.agent_status(k);
            let word = match st {
                Status::Checking => "Checking",
                Status::Ready => "Ready",
                Status::SignIn => "Sign in needed",
                Status::Missing => "Not installed",
            };
            row(ui, p, k.name(), word, |ui| {
                let id = ["m0", "m1", "m2"][n];
                field(ui, p, id, &mut self.cfg.models[n], "Default model", 170.0);
                match st {
                    Status::Missing => {
                        if btn(ui, p, Look::Plain, ic::DOWNLOAD_SIMPLE, "Install").clicked() {
                            self.consent = Some(k);
                        }
                    }
                    Status::SignIn => {
                        if btn(ui, p, Look::Plain, ic::SIGN_IN, "Sign in").clicked() {
                            self.sign_in(k);
                        }
                    }
                    _ => {}
                }
            });
        }
        if arrive(ui, |ui| btn(ui, p, Look::Plain, ic::ARROW_CLOCKWISE, "Check agents again")).clicked() {
            self.check_agents();
        }
        ui.add_space(18.0);
        row(ui, p, "Setup", "The questions from the first start", |ui| {
            if btn(ui, p, Look::Plain, "", "Run it again").clicked() {
                self.intro = Some(super::Intro::setup());
            }
        });
    }
}
