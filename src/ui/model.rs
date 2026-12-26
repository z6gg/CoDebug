//! Which model the agent runs on and how hard it thinks, as one small menu.

use eframe::egui::{ScrollArea, Ui};
use egui_phosphor::regular as ic;

use super::App;
use super::parts::{chip, fits, menu, pick, rule, say, seg};
use super::theme::{Pal, reg};
use crate::agent::{Access, Kind, Model, Status, Tune};
use crate::core::{Do, Phase};

fn word(effort: &str) -> &str {
    match effort {
        "" => "Default",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra high",
        "max" => "Max",
        e => e,
    }
}

impl App {
    pub fn tune(&self, k: Kind) -> Tune {
        let n = k as usize;
        Tune { model: self.cfg.models[n].trim().into(), effort: self.cfg.efforts[n].clone() }
    }

    /// Asks an agent for its models the first time someone wants to see them.
    pub fn offers(&mut self, k: Kind) -> Option<Vec<Model>> {
        let n = k as usize;
        if self.probe && !self.looked[n] && self.agent_status(k) == Status::Ready {
            self.looked[n] = true;
            let (all, wake) = (self.models.clone(), self.wake.clone());
            self.rt.spawn(async move {
                let got = k.models().await;
                all.lock().unwrap()[n] = Some(got);
                wake();
            });
        }
        self.models.lock().unwrap()[n].clone()
    }

    /// `rest` is the room that whatever comes after it needs.
    pub fn model_menu(&mut self, ui: &mut Ui, p: &Pal, k: Kind, rest: f32) {
        let n = k as usize;
        // every chat runs on its own, and what is picked is also where the next one begins
        let line = self.line();
        let was = {
            let s = line.state.lock().unwrap();
            if s.phase == Phase::Live && self.probe { s.tune.clone() } else { self.tune(k) }
        };
        let all = self.offers(k);
        let hint = match all {
            None if self.agent_status(k) == Status::Ready => "Asking your agent which models it has",
            None => "Your agent has to be ready first",
            _ => "Your agent did not say which models it has. You can type one in Settings",
        };
        if let Some(new) = choose(ui, p, all.as_deref().unwrap_or_default(), &was, rest, hint) {
            (self.cfg.models[n], self.cfg.efforts[n]) = (new.model.clone(), new.effort.clone());
            line.act(Do::Tune(new));
        }
    }

    /// The same for the agent of a friend, who has free access here and lets us pick.
    pub fn guest_models(&mut self, ui: &mut Ui, p: &Pal, rest: f32) {
        let line = self.line();
        let (all, was) = {
            let s = line.state.lock().unwrap();
            (s.models.clone(), s.tune.clone())
        };
        if self.cfg.guest != Access::Edit || all.is_empty() {
            return;
        }
        if let Some(new) = choose(ui, p, &all, &was, rest, "") {
            line.act(Do::Tune(new));
        }
    }
}

fn choose(ui: &mut Ui, p: &Pal, list: &[Model], was: &Tune, rest: f32, none: &str) -> Option<Tune> {
    let now = list.iter().find(|m| m.id == was.model);
    let mut name = match now {
        Some(m) if !m.name.is_empty() => m.name.clone(),
        _ if was.model.is_empty() => "Default model".into(),
        _ => was.model.clone(),
    };
    if !was.effort.is_empty() {
        name += &format!(", {}", word(&was.effort).to_lowercase());
    }
    if !fits(ui, &name, rest) {
        name.clear();
    }
    let c = chip(ui, p, ic::GAUGE, &name, true).on_hover_text("Model and effort");
    let mut new = was.clone();
    menu(ui, &c, |ui| {
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for m in list {
                let own = m.id.is_empty();
                let (name, hint) = if own { ("Default", &m.name) } else { (m.name.as_str(), &m.about) };
                if pick(ui, p, 440.0, name, hint, m.id == was.model) {
                    new.model = m.id.clone();
                    if !m.efforts.contains(&new.effort) {
                        new.effort.clear();
                    }
                }
            }
        });
        let efforts = now.map(|m| m.efforts.as_slice()).unwrap_or_default();
        if !efforts.is_empty() {
            rule(ui, p);
            say(ui, "Effort", reg(12.5), p.muted);
            let ids: Vec<&str> = [""].into_iter().chain(efforts.iter().map(|e| e.as_str())).collect();
            let words: Vec<&str> = ids.iter().map(|e| word(e)).collect();
            let at = ids.iter().position(|e| *e == was.effort).unwrap_or(0);
            if let Some(i) = seg(ui, p, "effort", &words, at) {
                new.effort = ids[i].into();
            }
        } else if list.len() < 2 && !none.is_empty() {
            say(ui, none, reg(13.0), p.muted);
        }
    });
    (new != *was).then_some(new)
}
