use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, vec2};

/// The colours of the Figma file. You are amber and your friend is blue, everywhere.
#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub you: Color32,
    pub you_dim: Color32,
    pub friend: Color32,
    pub friend_dim: Color32,
    pub ok: Color32,
    pub ok_dim: Color32,
    pub bad: Color32,
    pub bad_dim: Color32,
    pub ink: Color32,
}

const fn hex(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

pub const night: Pal = Pal {
    dark: true,
    bg: hex(0x12141c),
    panel: hex(0x191c27),
    raised: hex(0x222634),
    line: hex(0x2c3142),
    text: hex(0xeceef6),
    muted: hex(0x98a0b8),
    faint: hex(0x6b738c),
    you: hex(0xffb86b),
    you_dim: hex(0x33291f),
    friend: hex(0x7cc4ff),
    friend_dim: hex(0x1b2d40),
    ok: hex(0x7fd99a),
    ok_dim: hex(0x1a2c27),
    bad: hex(0xff7a7a),
    bad_dim: hex(0x33222a),
    ink: hex(0x1b1206),
};

pub const day: Pal = Pal {
    dark: false,
    bg: hex(0xf5f6fa),
    panel: hex(0xffffff),
    raised: hex(0xe8ebf4),
    line: hex(0xd3d8e6),
    text: hex(0x1a1d29),
    muted: hex(0x566079),
    faint: hex(0x7a839c),
    you: hex(0xa85400),
    you_dim: hex(0xffeeda),
    friend: hex(0x0f62a8),
    friend_dim: hex(0xe0effc),
    ok: hex(0x1b7a3d),
    ok_dim: hex(0xe0f5e7),
    bad: hex(0xc02f2f),
    bad_dim: hex(0xfde6e6),
    ink: hex(0xffffff),
};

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
            (TextStyle::Heading, bold(26.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 8.0);
        let v = &mut s.visuals;
        v.dark_mode = p.dark;
        v.override_text_color = None;
        v.panel_fill = p.bg;
        v.window_fill = p.panel;
        v.window_stroke = Stroke::new(1.0, p.line);
        v.window_corner_radius = CornerRadius::same(14);
        v.extreme_bg_color = p.bg;
        v.faint_bg_color = p.panel;
        v.hyperlink_color = p.friend;
        v.selection.bg_fill = p.friend.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, p.friend);
        v.text_cursor.stroke = Stroke::new(2.0, p.you);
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
            x.corner_radius = CornerRadius::same(8);
            x.expansion = 0.0;
        }
    });
}
