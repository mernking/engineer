use engineer_core::ThemeTokens;
use egui::{Color32, Visuals};

pub fn apply_theme(ctx: &egui::Context, tokens: &ThemeTokens) {
    let mut style = (*ctx.style()).clone();
    let mut v = if tokens.bg_primary[0] > 0.5 { Visuals::light() } else { Visuals::dark() };
    v.window_fill = to_color(tokens.surface);
    v.panel_fill = to_color(tokens.bg_secondary);
    v.faint_bg_color = to_color(tokens.bg_secondary);
    v.extreme_bg_color = to_color(tokens.bg_primary);
    v.code_bg_color = to_color(tokens.bg_secondary);
    v.selection.bg_fill = to_color(tokens.accent);
    v.selection.stroke.color = to_color(tokens.text_primary);
    v.widgets.noninteractive.bg_fill = to_color(tokens.surface);
    v.widgets.inactive.bg_fill = to_color(tokens.surface);
    v.widgets.hovered.bg_fill = to_color(tokens.bg_secondary);
    v.widgets.active.bg_fill = to_color(tokens.accent);
    style.visuals = v;
    ctx.set_style(style);
}

fn to_color(c: [f32;4]) -> Color32 {
    Color32::from_rgba_unmultiplied((c[0]*255.0) as u8, (c[1]*255.0) as u8, (c[2]*255.0) as u8, (c[3]*255.0) as u8)
}

pub fn accent_color32(tokens: &ThemeTokens) -> Color32 { to_color(tokens.accent) }
