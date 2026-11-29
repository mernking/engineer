//! Settings window - appearance and application settings.

use egui::{Ui, Color32, Grid, RichText};
use engineer_core::{Rgba, ThemeMode, ThemeTokens, DEFAULT_ACCENT_HEX};

/// Draw the Settings window.
///
/// Returns `true` if the theme tokens changed.
pub fn draw_settings(ui: &mut Ui, tokens: &mut ThemeTokens, mode: &mut ThemeMode, accent_hex: &mut String) -> bool {
    let mut changed = false;
    
    Grid::new("settings_grid")
        .num_columns(2)
        .spacing([20.0, 8.0])
        .show(ui, |ui| {
            // Theme mode
            ui.label("Theme mode");
            egui::ComboBox::from_id_salt("theme_mode")
                .selected_text(mode.label())
                .show_ui(ui, |ui| {
                    for m in ThemeMode::ALL {
                        if ui.selectable_value(mode, m, m.label()).changed() {
                            changed = true;
                        }
                    }
                });
            ui.end_row();

            // Accent color hex input
            ui.label("Accent color");
            let mut hex = accent_hex.clone();
            let response = ui.add(egui::TextEdit::singleline(&mut hex).hint_text("#rrggbb"));
            if response.changed() {
                if let Ok(rgba) = Rgba::from_hex(&hex) {
                    *accent_hex = hex;
                    *tokens = ThemeTokens::for_mode(*mode, rgba);
                    changed = true;
                }
            }
            // Color preview
            if let Ok(rgba) = Rgba::from_hex(&accent_hex) {
                ui.painter().rect_filled(
                    response.rect.expand(4.0),
                    4.0,
                    Color32::from_rgb(rgba.r, rgba.g, rgba.b),
                );
            }
            ui.end_row();

            // Preset colors
            ui.label("Presets");
            ui.horizontal(|ui| {
                for preset_hex in [
                    "#3b82f6", // blue (default)
                    "#22c55e", // green
                    "#eab308", // yellow
                    "#ef4444", // red
                    "#a855f7", // purple
                    "#ec4899", // pink
                    "#06b6d4", // cyan
                    "#f97316", // orange
                ] {
                    let rgba = Rgba::from_hex(preset_hex).unwrap();
                    let rect = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click()).0;
                    ui.painter().rect_filled(rect, 4.0, Color32::from_rgb(rgba.r, rgba.g, rgba.b));
                    if ui.rect_contains_pointer(rect) && ui.input(|i| i.pointer.primary_clicked()) {
                        *accent_hex = preset_hex.to_string();
                        *tokens = ThemeTokens::for_mode(*mode, rgba);
                        changed = true;
                    }
                }
            });
            ui.end_row();

            // Contrast warning
            if let Some(warning) = tokens.accent_warning() {
                ui.label("");
                ui.colored_label(Color32::YELLOW, RichText::new("⚠ ").size(14.0));
                ui.label(warning);
                ui.end_row();
            }

            // Reset to default
            ui.label("");
            if ui.button("Reset to default").clicked() {
                *mode = ThemeMode::Dark;
                *accent_hex = DEFAULT_ACCENT_HEX.to_string();
                *tokens = ThemeTokens::for_mode(ThemeMode::Dark, Rgba::from_hex(DEFAULT_ACCENT_HEX).unwrap());
                changed = true;
            }
            ui.end_row();
        });
    
    changed
}