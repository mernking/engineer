use egui::{Color32, CornerRadius, Stroke, Visuals, style::Selection, style::WidgetVisuals};
use engineer_core::{Rgba, ThemeTokens};

use crate::layout::UiDensity;

/// Convert a core `Rgba` into an egui `Color32`.
pub fn to_color32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Apply the semantic theme tokens to an egui context.
///
/// This replaces all default colors with the monochrome + accent system.
/// Call this once at startup and again whenever the theme changes.
pub fn apply_theme(ctx: &egui::Context, tokens: &ThemeTokens, density: UiDensity) {
    let mut visuals = Visuals::dark();

    // Base surfaces
    visuals.panel_fill = to_color32(tokens.background_secondary);
    visuals.window_fill = to_color32(tokens.surface);
    visuals.faint_bg_color = to_color32(tokens.background_primary);
    visuals.extreme_bg_color = to_color32(tokens.surface_elevated);

    // Widget backgrounds for all states
    visuals.widgets.noninteractive = widget_bg(tokens.background_secondary, tokens.border);
    visuals.widgets.inactive = widget_bg(tokens.surface, tokens.border);
    visuals.widgets.hovered = widget_bg(tokens.surface_elevated, tokens.accent);
    visuals.widgets.active = widget_bg(tokens.accent, tokens.accent);
    visuals.widgets.open = widget_bg(tokens.surface_elevated, tokens.accent);

    // Strokes
    visuals.widgets.noninteractive.bg_stroke = stroke(tokens.border);
    visuals.widgets.inactive.bg_stroke = stroke(tokens.border);
    visuals.widgets.hovered.bg_stroke = stroke(tokens.accent);
    visuals.widgets.active.bg_stroke = stroke(tokens.accent);
    visuals.widgets.open.bg_stroke = stroke(tokens.accent);

    // Selection. The stroke doubles as the text colour for selected
    // selectable labels in egui, so it must be a visible colour — never
    // Stroke::NONE, which paints selected text transparent.
    visuals.selection = Selection {
        bg_fill: to_color32(tokens.selection),
        stroke: Stroke::new(1.0, to_color32(tokens.text_primary)),
    };
    visuals.hyperlink_color = to_color32(tokens.accent);

    // Text colors
    visuals.widgets.noninteractive.fg_stroke = stroke(tokens.text_secondary);
    visuals.widgets.inactive.fg_stroke = stroke(tokens.text_primary);
    visuals.widgets.hovered.fg_stroke = stroke(tokens.text_primary);
    visuals.widgets.active.fg_stroke = stroke(tokens.on_accent);
    visuals.widgets.open.fg_stroke = stroke(tokens.text_primary);

    // Warning / error colors
    visuals.warn_fg_color = to_color32(tokens.warning);
    visuals.error_fg_color = to_color32(tokens.error);

    // Corner radius and shadows
    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.window_shadow = egui::epaint::Shadow::NONE;

    ctx.set_visuals(visuals);

    // Density: spacing only, the visual language is unchanged.
    let (item_spacing, button_padding, row_height) = density.metrics();
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(item_spacing.0, item_spacing.1);
        style.spacing.button_padding = egui::vec2(button_padding.0, button_padding.1);
        style.spacing.interact_size.y = row_height;
    });
}

fn widget_bg(bg: Rgba, border: Rgba) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: to_color32(bg),
        weak_bg_fill: to_color32(bg),
        bg_stroke: stroke(border),
        fg_stroke: Stroke::NONE,
        corner_radius: CornerRadius::same(4),
        expansion: 0.0,
    }
}

fn stroke(c: Rgba) -> Stroke {
    Stroke::new(1.0, to_color32(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engineer_core::{Rgba, ThemeMode, ThemeTokens};

    #[test]
    fn to_color32_maps_correctly() {
        let c = Rgba::from_hex("#3b82f6").unwrap();
        let color32 = to_color32(c);
        assert_eq!(color32.r(), 0x3b);
        assert_eq!(color32.g(), 0x82);
        assert_eq!(color32.b(), 0xf6);
        assert_eq!(color32.a(), 0xff);
    }

    #[test]
    fn apply_theme_sets_panel_fill() {
        let ctx = egui::Context::default();
        let tokens = ThemeTokens::for_mode(ThemeMode::Dark, Rgba::from_hex("#3b82f6").unwrap());
        apply_theme(&ctx, &tokens, UiDensity::Standard);
        let style = ctx.style_of(egui::Theme::Dark);
        assert_eq!(style.visuals.panel_fill, to_color32(tokens.background_secondary));
    }

    #[test]
    fn selected_text_stays_visible() {
        // Regression: selection stroke was Stroke::NONE, which egui uses as
        // the text colour for selected selectable labels (invisible text).
        let ctx = egui::Context::default();
        let tokens = ThemeTokens::for_mode(ThemeMode::Dark, Rgba::from_hex("#3b82f6").unwrap());
        apply_theme(&ctx, &tokens, UiDensity::Standard);
        let style = ctx.style_of(egui::Theme::Dark);
        assert!(style.visuals.selection.stroke.width > 0.0);
        assert_eq!(
            style.visuals.selection.stroke.color,
            to_color32(tokens.text_primary)
        );
    }

    #[test]
    fn density_changes_row_height() {
        let ctx = egui::Context::default();
        let tokens = ThemeTokens::for_mode(ThemeMode::Dark, Rgba::from_hex("#3b82f6").unwrap());

        apply_theme(&ctx, &tokens, UiDensity::Compact);
        let compact = ctx.style_of(egui::Theme::Dark).spacing.interact_size.y;

        apply_theme(&ctx, &tokens, UiDensity::Comfortable);
        let comfortable = ctx.style_of(egui::Theme::Dark).spacing.interact_size.y;

        assert!(compact < comfortable, "compact={compact} comfortable={comfortable}");
        assert_eq!(compact, UiDensity::Compact.metrics().2);
    }
}