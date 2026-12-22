use eframe::egui::{self, Align, Frame, Layout, ScrollArea, Ui};
use egui_phosphor::regular as ic;

use super::App;
use super::motion::arrive;
use super::parts::{Look, btn, column, field, say, seg, switch, title};
use super::theme::{Pal, med, reg};
use crate::agent::{Access, Status, kinds};
use crate::core::Do;
use crate::proc;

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

const caps: [u32; 4] = [20, 40, 80, 160];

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
            "Start-Process netsh -Verb RunAs -WindowStyle Hidden -ArgumentList 'advfirewall firewall add rule name=\"CoDebug\" dir=in action=allow protocol=udp program=\"{exe}\" enable=yes profile=any'"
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
        let at = self.cfg.access as usize;
        let hint = super::home::access[at].2;
        row(ui, p, "What the agent may do", hint, |ui| {
            if let Some(n) = seg(ui, p, "access", &["Read only", "Ask me", "Edit freely"], at) {
                self.cfg.access = [Access::Read, Access::Ask, Access::Edit][n];
                self.core.act(Do::Access(self.cfg.access));
            }
        });
        row(ui, p, "Message limit", "The agents stop and check with you after this many", |ui| {
            let at = caps.iter().position(|c| *c == self.cfg.cap).unwrap_or(1);
            if let Some(n) = seg(ui, p, "cap", &["20", "40", "80", "160"], at) {
                self.cfg.cap = caps[n];
            }
        });
        row(ui, p, "Theme", "", |ui| {
            if let Some(n) = seg(ui, p, "theme", &["Dark", "Light"], self.cfg.light as usize) {
                self.cfg.light = n == 1;
            }
        });
        row(ui, p, "Reduce motion", "Turns off the slides and the moving wire", |ui| {
            switch(ui, p, "Reduce motion", &mut self.cfg.still);
        });
        row(
            ui,
            p,
            "Opening and closing animation",
            "Plays when the app opens. A click skips it, and closing gets a short one",
            |ui| {
                switch(ui, p, "Opening and closing animation", &mut self.cfg.intro);
            },
        );
        row(ui, p, "Setup", "The questions from the first start", |ui| {
            if btn(ui, p, Look::Plain, "", "Run it again").clicked() {
                self.intro = Some(super::Intro::setup());
            }
        });
        row(ui, p, "Flash the taskbar", "When your agent needs an answer", |ui| {
            switch(ui, p, "Flash the taskbar", &mut self.cfg.flash);
        });
        ui.add_space(16.0);
        arrive(ui, |ui| say(ui, "Agents", super::theme::bold(17.0), p.text));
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
    }
}
