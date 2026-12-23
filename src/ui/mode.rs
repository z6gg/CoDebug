//! What the agent may do, as a button and a menu. The light around the box you write in follows it.

use eframe::egui::{Color32, Response, Ui};
use egui_phosphor::regular as ic;

use super::App;
use super::glow::wheel;
use super::parts::{chip_in, mix, pick_in, rule};
use super::theme::Pal;
use crate::agent::{Access, Status, kinds};
use crate::away::Judge;
use crate::core::{Do, Phase, Role};

fn pic(a: Access) -> &'static str {
    [ic::EYE, ic::SHIELD_CHECK, ic::LIGHTNING, ic::SHIELD_WARNING][a as usize]
}

/// The button that says what the agent may do.
pub fn button(ui: &mut Ui, p: &Pal, a: Access, label: &str) -> Response {
    if a == Access::Full {
        return chip_in(ui, p, pic(a), label, true, Some(&|u| mix(p.bad, p.you, u)));
    }
    if a != Access::Edit {
        return chip_in(ui, p, pic(a), label, true, None);
    }
    let over = if p.dark { Color32::WHITE } else { Color32::BLACK };
    chip_in(ui, p, pic(a), label, true, Some(&|u| mix(wheel(u * 0.4, p), over, 0.3)))
}

/// One of the choices in its menu.
pub fn choice(ui: &mut Ui, p: &Pal, wide: f32, (a, name, hint): (Access, &str, &str), on: bool) -> bool {
    pick_in(ui, p, wide, Some((pic(a), [p.friend, p.muted, p.you, p.bad][a as usize])), name, hint, on)
}

impl App {
    /// Our agent that can answer for us, the picked one first.
    fn judge(&self) -> Option<Judge> {
        let first = std::iter::once(self.cfg.kind).chain(kinds);
        let k = first.into_iter().find(|k| self.agent_status(*k) == Status::Ready)?;
        Some(Judge { kind: k, exe: k.find()?, tune: self.tune(k) })
    }

    /// The button above, or who answers for you.
    pub fn may_button(&self, ui: &mut Ui, p: &Pal, a: Access, label: &str) -> Response {
        let away = self.core.state.lock().unwrap().away;
        match away.filter(|_| a != Access::Full) {
            Some(k) => {
                let word = format!("{} answers for you", k.name());
                chip_in(ui, p, ic::ROBOT, &word, true, Some(&|u| mix(p.friend, p.you, u)))
            }
            None => button(ui, p, a, label),
        }
    }

    /// At the end of each of those menus: your agent answers while you are away.
    pub fn away_choice(&mut self, ui: &mut Ui, p: &Pal, wide: f32, a: Access) {
        // nothing is asked then
        if a == Access::Full {
            return;
        }
        rule(ui, p);
        let on = self.core.state.lock().unwrap().away.is_some();
        let judge = self.judge();
        let hint = match &judge {
            Some(j) => format!("{} says yes or no to each request until the session ends. What only you can decide waits", j.kind.name()),
            None => "This needs an agent on this PC. You can set one up in Settings".into(),
        };
        let pic = Some((ic::ROBOT, p.friend));
        if pick_in(ui, p, wide, pic, "My agent answers while I'm away", &hint, on) && (on || judge.is_some()) {
            self.core.act(Do::Away(judge.filter(|_| !on)));
        }
    }

    /// What the agent on screen may do.
    pub fn may(&self) -> Access {
        let (role, idle) = {
            let s = self.core.state.lock().unwrap();
            (s.role, s.phase == Phase::Idle)
        };
        match role {
            Role::Guest => self.cfg.guest,
            Role::Lead => self.cfg.lead,
            Role::Pair if idle && self.cfg.remote && self.visit.is_some() => self.cfg.guest,
            Role::Pair if idle && self.cfg.remote => self.cfg.lead,
            Role::Pair => self.cfg.access,
        }
    }
}
