//! The look follows what the agent may do: cool and quiet while it only reads, the usual colours
//! while it asks, and warm and busy once it works freely.

use std::f32::consts::TAU;

use eframe::egui::{Color32, Context, Id, LayerId, Order, Pos2, Rect, Response, Ui, vec2};
use egui_phosphor::regular as ic;

use super::App;
use super::glow::{band, halo, wheel};
use super::intro::tint;
use super::motion::land;
use super::parts::{chip_in, mix, pick_in};
use super::theme::Pal;
use crate::agent::Access;
use crate::core::{Phase, Role};

/// How long the light takes to run across the window.
const long: f32 = 1.3;

pub struct Mode {
    was: Option<([Access; 3], usize)>,
    pub at: f64,
    from: Pos2,
}

impl Default for Mode {
    fn default() -> Self {
        Self { was: None, at: -9.0, from: Pos2::ZERO }
    }
}

fn pic(a: Access) -> &'static str {
    [ic::EYE, ic::SHIELD_CHECK, ic::LIGHTNING][a as usize]
}

/// The button that says what the agent may do.
pub fn button(ui: &mut Ui, p: &Pal, a: Access, label: &str) -> Response {
    if a != Access::Edit {
        return chip_in(ui, p, pic(a), label, true, None);
    }
    let (t, awake) = ui.input(|i| (i.time as f32 % 1000.0, i.viewport().focused != Some(false)));
    let t = if p.still { 0.0 } else { t };
    if awake && !p.still {
        ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    }
    let over = if p.dark { Color32::WHITE } else { Color32::BLACK };
    chip_in(ui, p, pic(a), label, true, Some(&|u| mix(wheel(u * 0.4 - t * 0.17, p), over, 0.3)))
}

/// One of the choices in its menu.
pub fn choice(ui: &mut Ui, p: &Pal, wide: f32, (a, name, hint): (Access, &str, &str), on: bool) -> bool {
    pick_in(ui, p, wide, Some((pic(a), [p.friend, p.muted, p.you][a as usize])), name, hint, on)
}

/// A little light around the button that starts it.
pub fn eager(ui: &Ui, p: &Pal, r: Rect) {
    halo(ui, p, r, 8.0, 0.8 * p.free(), 16.0);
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

    /// A ring of light runs across the window from where the choice was made.
    pub fn burst(&mut self, ctx: &Context, p: &Pal, now: f64) {
        let r = ctx.viewport_rect();
        let new = ([self.cfg.access, self.cfg.lead, self.cfg.guest], self.may() as usize);
        // going to the other tab can change it too, but that is not a choice
        if self.mode.was.is_some_and(|w| w.0 != new.0 && w.1 != new.1) {
            self.mode.at = now;
            self.mode.from = ctx.input(|i| i.pointer.latest_pos()).unwrap_or(r.center());
        }
        self.mode.was = Some(new);
        let t = (now - self.mode.at) as f32 / long;
        if p.still || !(0.0..1.0).contains(&t) {
            return;
        }
        ctx.request_repaint();
        let from = self.mode.from;
        let size = land(t) * r.size().length();
        let k = [0.22, 0.22, 0.6][new.1] * (1.0 - t).powf(1.4);
        let line: Vec<_> = (0..120)
            .map(|i| {
                let a = TAU * i as f32 / 120.0;
                let out = vec2(a.cos(), a.sin());
                (from + out * size, out)
            })
            .collect();
        let deep = 260.0;
        let rows = [-1.0, -0.72, -0.48, -0.28, -0.12, -0.03, 0.0, 0.05].map(|d: f32| (d * deep).max(-size));
        let paint = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("burst")));
        paint.add(band(&line, &rows, |i, d| {
            let seen = if d > 0.0 { 0.0 } else { (1.0 + d / deep).powi(3) };
            tint(wheel(i as f32 / 120.0 + t * 0.3, p), k * seen, p)
        }));
    }
}
