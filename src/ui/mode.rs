//! What the agent may do, as a button and a menu. The light around the box you write in follows it.

use eframe::egui::{Color32, Response, Ui};
use egui_phosphor::regular as ic;

use super::App;
use super::glow::wheel;
use super::parts::{chip_in, mix, pick_in};
use super::theme::Pal;
use crate::agent::Access;
use crate::core::{Phase, Role};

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
