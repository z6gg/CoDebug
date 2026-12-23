use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, TextStyle, vec2};

/// Neutral greys for everything, white for the one main action. The only colours
/// with a meaning are amber for you and blue for your friend.
#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    /// no motion, from the settings
    pub still: bool,
    /// how much the agent may do: 0 it only reads, 1 it asks, 2 it works freely
    pub heat: f32,
    /// around the page: title bar and sidebar
    pub shell: Color32,
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub main: Color32,
    pub ink: Color32,
    pub you: Color32,
    pub you_dim: Color32,
    pub friend: Color32,
    pub friend_dim: Color32,
    pub ok: Color32,
    pub ok_dim: Color32,
    pub bad: Color32,
    pub bad_dim: Color32,
}

pub const fn hex(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

pub const night: Pal = Pal {
    dark: true,
    still: false,
    heat: 1.0,
    shell: hex(0x131315),
    bg: hex(0x0a0a0b),
    panel: hex(0x161618),
    raised: hex(0x222225),
    line: hex(0x2a2a2e),
    text: hex(0xececef),
    muted: hex(0xa3a3ab),
    faint: hex(0x7d7d87),
    main: hex(0xf2f2f4),
    ink: hex(0x111113),
    you: hex(0xf8a663),
    you_dim: hex(0x2a2017),
    friend: hex(0x82acf8),
    friend_dim: hex(0x17212f),
    ok: hex(0x81c995),
    ok_dim: hex(0x122219),
    bad: hex(0xf28b82),
    bad_dim: hex(0x2c1919),
};

pub const day: Pal = Pal {
    dark: false,
    still: false,
    heat: 1.0,
    shell: hex(0xf0f0f2),
    bg: hex(0xfcfcfd),
    panel: hex(0xffffff),
    raised: hex(0xe6e6ea),
    line: hex(0xdedee3),
    text: hex(0x1b1b1f),
    muted: hex(0x5a5a64),
    faint: hex(0x72727c),
    main: hex(0x1b1b1f),
    ink: hex(0xffffff),
    you: hex(0x9a5200),
    you_dim: hex(0xfdf0e1),
    friend: hex(0x0b57d0),
    friend_dim: hex(0xe8f0fe),
    ok: hex(0x188038),
    ok_dim: hex(0xe6f4ea),
    bad: hex(0xc5221f),
    bad_dim: hex(0xfce8e6),
};

impl Pal {
    /// Between the two themes, `t` is 1 for the light one.
    pub fn between(t: f32, still: bool) -> Self {
        let f = |a: Color32, b: Color32| a.lerp_to_gamma(b, t);
        let (a, b) = (night, day);
        Self {
            dark: t < 0.5,
            still,
            heat: 1.0,
            shell: f(a.shell, b.shell),
            bg: f(a.bg, b.bg),
            panel: f(a.panel, b.panel),
            raised: f(a.raised, b.raised),
            line: f(a.line, b.line),
            text: f(a.text, b.text),
            muted: f(a.muted, b.muted),
            faint: f(a.faint, b.faint),
            main: f(a.main, b.main),
            ink: f(a.ink, b.ink),
            you: f(a.you, b.you),
            you_dim: f(a.you_dim, b.you_dim),
            friend: f(a.friend, b.friend),
            friend_dim: f(a.friend_dim, b.friend_dim),
            ok: f(a.ok, b.ok),
            ok_dim: f(a.ok_dim, b.ok_dim),
            bad: f(a.bad, b.bad),
            bad_dim: f(a.bad_dim, b.bad_dim),
        }
    }

    /// Cooler while the agent only reads, warmer when it works freely.
    pub fn heated(self, heat: f32) -> Self {
        let (tone, k) = if heat < 1.0 { (hex(0x2f8fd8), 1.0 - heat) } else { (hex(0xff4a5c), heat - 1.0) };
        let f = |c: Color32, much: f32| c.lerp_to_gamma(tone, much * k);
        Self {
            heat,
            shell: f(self.shell, 0.055),
            bg: f(self.bg, 0.022),
            panel: f(self.panel, 0.04),
            raised: f(self.raised, 0.09),
            line: f(self.line, 0.17),
            ..self
        }
    }

    /// The one of three that fits how much the agent may do, or something between two of them.
    pub fn by(&self, v: [f32; 3]) -> f32 {
        let i = (self.heat as usize).min(1);
        egui::lerp(v[i]..=v[i + 1], self.heat - i as f32)
    }

    pub fn hue(&self, v: [u32; 3]) -> Color32 {
        let i = (self.heat as usize).min(1);
        hex(v[i]).lerp_to_gamma(hex(v[i + 1]), self.heat - i as f32)
    }

    /// From 0 to 1 as the agent gets a free hand.
    pub fn free(&self) -> f32 {
        (self.heat - 1.0).max(0.0)
    }

    /// One of the two themes itself, for what is kept for longer than a frame.
    pub fn pure(&self) -> Self {
        if self.dark { night } else { day }
    }
}

pub fn reg(s: f32) -> FontId {
    FontId::proportional(s)
}
pub fn med(s: f32) -> FontId {
    FontId::new(s, FontFamily::Name("medium".into()))
}
pub fn bold(s: f32) -> FontId {
    FontId::new(s, FontFamily::Name("bold".into()))
}
pub fn mono(s: f32) -> FontId {
    FontId::monospace(s)
}

pub fn fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let files: [(&str, &'static [u8]); 5] = [
        ("sans", include_bytes!("../../assets/sans.ttf")),
        ("medium", include_bytes!("../../assets/medium.ttf")),
        ("bold", include_bytes!("../../assets/bold.ttf")),
        ("mono", include_bytes!("../../assets/mono.ttf")),
        ("arabic", include_bytes!("../../assets/arabic.ttf")),
    ];
    for (n, b) in files {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
    }
    if let Some(p) = f.families.get_mut(&FontFamily::Proportional) {
        p.insert(0, "sans".into());
        p.insert(1, "arabic".into());
    }
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    let rest: Vec<String> = f.families[&FontFamily::Proportional][1..].to_vec();
    for n in ["medium", "bold"] {
        let mut v = vec![n.to_owned()];
        v.extend(rest.iter().cloned());
        f.families.insert(FontFamily::Name(n.into()), v);
    }
    if let Some(m) = f.families.get_mut(&FontFamily::Monospace) {
        m.insert(0, "mono".into());
        m.insert(1, "arabic".into());
    }
    ctx.set_fonts(f);
}

pub fn style(ctx: &egui::Context, p: &Pal) {
    ctx.set_theme(if p.dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, reg(12.0)),
            (TextStyle::Body, reg(14.0)),
            (TextStyle::Button, med(14.0)),
            (TextStyle::Heading, bold(24.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.animation_time = 0.16;
        s.spacing.button_padding = vec2(12.0, 8.0);
        let v = &mut s.visuals;
        v.dark_mode = p.dark;
        v.override_text_color = None;
        v.panel_fill = p.bg;
        v.window_fill = p.panel;
        v.window_stroke = Stroke::new(1.0, p.line);
        v.window_corner_radius = CornerRadius::same(14);
        v.menu_corner_radius = CornerRadius::same(12);
        v.popup_shadow =
            Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if p.dark { 120 } else { 36 }) };
        v.extreme_bg_color = p.bg;
        v.faint_bg_color = p.panel;
        v.hyperlink_color = p.friend;
        v.selection.bg_fill = p.friend.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, p.friend);
        v.text_cursor.stroke = Stroke::new(1.5, p.text);
        let w = &mut v.widgets;
        for (x, fill, ink) in [
            (&mut w.noninteractive, p.panel, p.text),
            (&mut w.inactive, p.raised, p.text),
            (&mut w.hovered, p.line, p.text),
            (&mut w.active, p.line, p.text),
            (&mut w.open, p.raised, p.text),
        ] {
            x.bg_fill = fill;
            x.weak_bg_fill = fill;
            x.fg_stroke = Stroke::new(1.0, ink);
            x.bg_stroke = Stroke::new(1.0, p.line);
            x.corner_radius = CornerRadius::same(9);
            x.expansion = 0.0;
        }
    });
}
