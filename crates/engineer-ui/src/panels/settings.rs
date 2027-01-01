//! Preferences dialog — sidebar categories (General / Layout / Graphics),
//! profile saving, and Apply/OK/Cancel semantics.
//!
//! Edits accumulate in the [`SettingsModel`] (owned by the desktop app
//! while the dialog is open); nothing is written back until Apply/OK.
//! Cancel discards the model.

use egui::{Color32, Grid, RichText, ScrollArea, Slider, Ui};
use engineer_core::{MonochromeIntensity, Rgba, ThemeMode, ThemeTokens, DEFAULT_ACCENT_HEX};

use crate::layout::{DomainToggles, RenderingQuality, UiDensity};

/// Which preferences page is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsPage {
    #[default]
    General,
    Layout,
    Graphics,
    Assistant,
    Physics,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 5] = [
        SettingsPage::General,
        SettingsPage::Layout,
        SettingsPage::Graphics,
        SettingsPage::Assistant,
        SettingsPage::Physics,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsPage::General => "General",
            SettingsPage::Layout => "Layout",
            SettingsPage::Graphics => "Graphics",
            SettingsPage::Assistant => "Assistant",
            SettingsPage::Physics => "Physics",
        }
    }
}

/// What the dialog asks the caller (desktop) to do.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsAction {
    None,
    Apply,
    Ok,
    Cancel,
    ImportProfile,
    SaveProfile(String),
    LoadProfile(String),
    /// Reset-layout was requested on the Layout page (with Apply).
    ResetLayout,
}

/// Editable settings state for one dialog session.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsModel {
    pub page: SettingsPage,
    pub search: String,
    // Appearance. The write destination follows the final override
    // checkbox state (see desktop `store_appearance_from_model`).
    pub mode: ThemeMode,
    pub accent_hex: String,
    pub intensity: MonochromeIntensity,
    pub use_project_appearance: bool,
    /// Override state when the dialog opened (provenance only; the write
    /// destination is the final checkbox state at Apply time).
    pub editing_project: bool,
    // Layout
    pub density: UiDensity,
    pub panel_left: bool,
    pub panel_right: bool,
    pub panel_bottom: bool,
    // Graphics / viewport
    pub grid_contrast: f32,
    pub selection_outline: f32,
    pub overlay_opacity: f32,
    pub rendering_quality: RenderingQuality,
    pub textured_materials: bool,
    pub domains: DomainToggles,
    /// MuJoCo settings (M23).
    pub mujoco_timestep: f32,
    pub mujoco_iterations: u32,
    // Assistant (AI agent)
    pub ai_provider: String,
    pub ai_base_url: String,
    pub ai_model: String,
    pub ai_api_key: String,
    pub ai_permission: String,
    /// True when ENGINEER_AI_API_KEY is set in the environment (the
    /// field below is then only a fallback). Display-only.
    pub ai_key_from_env: bool,
    // Profiles (runtime only)
    pub profiles: Vec<String>,
    pub profile_name: String,
    pub selected_profile: Option<String>,
}

impl SettingsModel {
    /// Preview tokens for the model as currently edited (contrast warning).
    pub fn preview_tokens(&self) -> ThemeTokens {
        let accent = Rgba::from_hex(&self.accent_hex)
            .unwrap_or_else(|_| Rgba::from_hex(DEFAULT_ACCENT_HEX).unwrap());
        ThemeTokens::for_mode_intensity(self.mode, accent, self.intensity)
    }

    /// Restore defaults for one page only ("Restore page defaults").
    pub fn reset_page(&mut self, page: SettingsPage) {
        match page {
            SettingsPage::General => {
                self.mode = ThemeMode::Dark;
                self.accent_hex = DEFAULT_ACCENT_HEX.to_string();
                self.intensity = MonochromeIntensity::Standard;
                self.use_project_appearance = false;
            }
            SettingsPage::Layout => {
                self.density = UiDensity::Standard;
                self.panel_left = true;
                self.panel_right = true;
                self.panel_bottom = true;
            }
            SettingsPage::Graphics => {
                self.grid_contrast = 1.0;
                self.selection_outline = 0.6;
                self.overlay_opacity = 0.85;
                self.rendering_quality = RenderingQuality::Medium;
                self.textured_materials = false;
            }
            SettingsPage::Assistant => {
                self.ai_provider = "openai".to_string();
                self.ai_base_url = String::new();
                self.ai_model = String::new();
                self.ai_permission = "ask".to_string();
                // The API key is deliberately kept when resetting the page.
            }
            SettingsPage::Physics => {
                self.domains = DomainToggles::default();
                self.mujoco_timestep = 0.002;
                self.mujoco_iterations = 0;
            }
        }
    }
}

/// Draw the whole Preferences dialog body. Returns the action requested
/// by a button this frame (`SettingsAction::None` while merely editing).
pub fn draw_settings(ui: &mut Ui, model: &mut SettingsModel) -> SettingsAction {
    let mut action = SettingsAction::None;

    // Header row: title left, search right.
    egui::Sides::new()
        .show(
            ui,
            |ui| {
                ui.heading("Preferences");
            },
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut model.search)
                        .hint_text("Search preferences")
                        .desired_width(220.0),
                );
            },
        );
    ui.separator();

    // One fixed-width sidebar + one scrolling content column. Sections
    // always stack vertically (never side-by-side), and every field
    // fills the content width so pages line up at any window size.
    let sidebar_width = 180.0;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(sidebar_width);
            ui.set_max_width(sidebar_width);
            ui.weak("WORKSPACE");
            for page in SettingsPage::ALL {
                if page == SettingsPage::Physics {
                    ui.add_space(6.0);
                    ui.weak("PHYSICS");
                }
                if !model.search.is_empty()
                    && !page.label().to_lowercase().contains(&model.search.to_lowercase())
                {
                    continue;
                }
                ui.scope(|ui| {
                    ui.set_width(sidebar_width);
                    if ui
                        .selectable_label(model.page == page, page.label())
                        .clicked()
                    {
                        model.page = page;
                    }
                });
            }
        });

        ui.separator();

        // Content page: takes the remaining width and the row height.
        ScrollArea::vertical()
            .id_salt("settings_content")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let page_action = match model.page {
                    SettingsPage::General => draw_general_page(ui, model),
                    SettingsPage::Layout => draw_layout_page(ui, model),
                    SettingsPage::Graphics => draw_graphics_page(ui, model),
                    SettingsPage::Assistant => draw_assistant_page(ui, model),
                    SettingsPage::Physics => draw_physics_page(ui, model),
                };
                if page_action != SettingsAction::None {
                    action = page_action;
                }
            });
    });

    ui.separator();

    // Bottom bar: restore (left), Cancel / Apply / OK (right).
    ui.horizontal(|ui| {
        if ui.button("Restore page defaults").clicked() {
            model.reset_page(model.page);
            action = SettingsAction::Apply;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let selection = ui.visuals().selection.clone();
            let ok = egui::Button::new(
                RichText::new("OK").color(selection.stroke.color),
            )
            .fill(selection.bg_fill);
            if ui.add(ok).clicked() {
                action = SettingsAction::Ok;
            }
            if ui.button("Apply").clicked() {
                action = SettingsAction::Apply;
            }
            if ui.button("Cancel").clicked() {
                action = SettingsAction::Cancel;
            }
        });
    });

    action
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.strong(title);
    ui.separator();
    ui.add_space(2.0);
}

fn draw_general_page(ui: &mut Ui, model: &mut SettingsModel) -> SettingsAction {
    let mut action = SettingsAction::None;

    ui.vertical(|ui| {
        ui.heading("General");
        ui.add_space(2.0);

        section(ui, "Appearance");
        {
            let preview = model.preview_tokens();
            let width = ui.available_width().max(200.0);
            Grid::new("appearance_grid")
                .num_columns(2)
                .spacing([20.0, 10.0])
                .show(ui, |ui| {
                    ui.label("Theme mode");
                    egui::ComboBox::from_id_salt("theme_mode")
                        .selected_text(model.mode.label())
                        .show_ui(ui, |ui| {
                            for m in ThemeMode::ALL {
                                ui.selectable_value(&mut model.mode, m, m.label());
                            }
                        });
                    ui.end_row();

                    ui.label("Accent color");
                    let mut hex = model.accent_hex.clone();
                    let response =
                        ui.add(egui::TextEdit::singleline(&mut hex).hint_text("#rrggbb").desired_width(width - 180.0));
                    if response.changed() && Rgba::from_hex(&hex).is_ok() {
                        model.accent_hex = hex;
                    }
                    if let Ok(rgba) = Rgba::from_hex(&model.accent_hex) {
                        ui.painter().rect_filled(
                            response.rect.expand(4.0),
                            4.0,
                            Color32::from_rgb(rgba.r, rgba.g, rgba.b),
                        );
                    }
                    ui.end_row();

                    ui.label("Presets");
                    ui.horizontal(|ui| {
                        for preset_hex in [
                            "#3b82f6", "#22c55e", "#eab308", "#ef4444", "#a855f7", "#ec4899",
                            "#06b6d4", "#f97316",
                        ] {
                            let rgba = Rgba::from_hex(preset_hex).unwrap();
                            let rect = ui
                                .allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click())
                                .0;
                            ui.painter().rect_filled(
                                rect,
                                4.0,
                                Color32::from_rgb(rgba.r, rgba.g, rgba.b),
                            );
                            if ui.rect_contains_pointer(rect)
                                && ui.input(|i| i.pointer.primary_clicked())
                            {
                                model.accent_hex = preset_hex.to_string();
                            }
                        }
                    });
                    ui.end_row();

                    if let Some(warning) = preview.accent_warning() {
                        ui.label("");
                        ui.colored_label(ui.visuals().warn_fg_color, "Warning:");
                        ui.label(warning);
                        ui.end_row();
                    }

                    ui.label("Monochrome intensity");
                    egui::ComboBox::from_id_salt("intensity")
                        .selected_text(model.intensity.label())
                        .show_ui(ui, |ui| {
                            for value in MonochromeIntensity::ALL {
                                ui.selectable_value(
                                    &mut model.intensity,
                                    value,
                                    value.label(),
                                );
                            }
                        });
                    ui.end_row();
                });
        }

        ui.add_space(6.0);
        ui.separator();
        section(ui, &format!("Profiles ({} saved)", model.profiles.len()));
        {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut model.profile_name)
                        .hint_text("Name this setup")
                        .desired_width(220.0),
                );
                let name = model.profile_name.trim().to_string();
                if ui
                    .add_enabled(!name.is_empty(), egui::Button::new("Save as new"))
                    .clicked()
                {
                    action = SettingsAction::SaveProfile(name);
                }
                if ui.button("Import...").clicked() {
                    action = SettingsAction::ImportProfile;
                }
            });
            ui.add_space(4.0);
            if model.profiles.is_empty() {
                ui.weak("No saved profiles yet. Name this setup and choose Save as new.");
            }
            for name in model.profiles.clone() {
                let selected = model.selected_profile.as_deref() == Some(name.as_str());
                if ui.selectable_label(selected, &name).clicked() {
                    model.selected_profile = Some(name.clone());
                    action = SettingsAction::LoadProfile(name);
                }
            }
        }

        ui.add_space(6.0);
        ui.separator();
        section(ui, "Project appearance");
        {
            ui.checkbox(
                &mut model.use_project_appearance,
                "Use project appearance (theme, accent, intensity)",
            );
            if model.use_project_appearance {
                ui.weak("On Apply/OK these appearance settings are saved to this project. Application settings keep their own values.");
            } else {
                ui.weak("On Apply/OK these appearance settings are saved as the application appearance. Turn the override on to save them to this project instead.");
            }
        }
    });

    action
}

fn draw_layout_page(ui: &mut Ui, model: &mut SettingsModel) -> SettingsAction {
    let mut action = SettingsAction::None;

    ui.vertical(|ui| {
        ui.heading("Layout");
        ui.add_space(2.0);

        section(ui, "Interface density");
        {
            Grid::new("layout_grid")
                .num_columns(2)
                .spacing([20.0, 10.0])
                .show(ui, |ui| {
                    ui.label("Density");
                    egui::ComboBox::from_id_salt("density")
                        .selected_text(model.density.label())
                        .show_ui(ui, |ui| {
                            for value in UiDensity::ALL {
                                ui.selectable_value(
                                    &mut model.density,
                                    value,
                                    value.label(),
                                );
                            }
                        });
                    ui.end_row();
                });
        }

        ui.add_space(6.0);
        ui.separator();
        section(ui, "Panels");
        {
            ui.checkbox(&mut model.panel_left, "Scene Explorer");
            ui.checkbox(&mut model.panel_right, "Properties / Programs");
            ui.checkbox(&mut model.panel_bottom, "Console / Timeline / Agent");
            ui.add_space(4.0);
            ui.weak("Tip: every panel's header has a Dock menu — drag panels to the left, right, or bottom edge from there.");
            if ui.button("Reset layout to defaults").clicked() {
                action = SettingsAction::ResetLayout;
            }
        }
    });

    action
}

fn draw_graphics_page(ui: &mut Ui, model: &mut SettingsModel) -> SettingsAction {
    ui.vertical(|ui| {
        ui.heading("Graphics");
        ui.add_space(2.0);

        section(ui, "Viewport");
        {
            Grid::new("graphics_grid")
                .num_columns(2)
                .spacing([20.0, 10.0])
                .show(ui, |ui| {
                    ui.label("Grid contrast");
                    ui.add(Slider::new(&mut model.grid_contrast, 0.2..=1.5).suffix("x"));
                    ui.end_row();

                    ui.label("Selection outline");
                    ui.add(Slider::new(&mut model.selection_outline, 0.0..=1.0));
                    ui.end_row();

                    ui.label("Overlay opacity");
                    ui.add(Slider::new(&mut model.overlay_opacity, 0.3..=1.0));
                    ui.end_row();

                    ui.label("Rendering quality");
                    egui::ComboBox::from_id_salt("rendering_quality")
                        .selected_text(model.rendering_quality.label())
                        .show_ui(ui, |ui| {
                            for value in RenderingQuality::ALL {
                                ui.selectable_value(
                                    &mut model.rendering_quality,
                                    value,
                                    value.label(),
                                );
                            }
                        });
                    ui.end_row();

                    ui.label("Textured materials");
                    ui.checkbox(&mut model.textured_materials, "URDF colors and finishes");
                    ui.end_row();
                });
            ui.weak("Off by default: links render as flat grayscale boxes. Turn on to use each URDF material's color.");
        }
    });

    // The ResetLayout action is produced on the Layout page; Graphics has
    // no page-level actions beyond direct model edits.
    SettingsAction::None
}

fn draw_assistant_page(ui: &mut Ui, model: &mut SettingsModel) -> SettingsAction {
    // Sections stack vertically (never side-by-side) and every field
    // fills the content width, matching the other preferences pages.
    ui.vertical(|ui| {
        ui.heading("Assistant");
        ui.add_space(2.0);
        ui.weak("The internal AI agent works in the Agent tab (right panel by default). It can list robots, move joints/motors, solve IK, and read/write/compile/run controller programs.");
        ui.add_space(8.0);

        ui.strong("AI provider");
        ui.separator();
        let width = ui.available_width().max(200.0);
        egui::Grid::new("ai_grid")
            .num_columns(2)
            .spacing([20.0, 10.0])
            .show(ui, |ui| {
                ui.label("Provider");
                let provider_label = match model.ai_provider.as_str() {
                    "anthropic" => "Anthropic (Messages API)",
                    _ => "OpenAI-compatible",
                };
                egui::ComboBox::from_id_salt("ai_provider")
                    .selected_text(provider_label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut model.ai_provider,
                            "openai".to_string(),
                            "OpenAI-compatible",
                        );
                        ui.selectable_value(
                            &mut model.ai_provider,
                            "anthropic".to_string(),
                            "Anthropic (Messages API)",
                        );
                    });
                ui.end_row();

                ui.label("Base URL");
                let hint = if model.ai_provider == "anthropic" {
                    "https://api.anthropic.com"
                } else {
                    "https://api.openai.com/v1"
                };
                ui.add(
                    egui::TextEdit::singleline(&mut model.ai_base_url)
                        .hint_text(hint)
                        .desired_width(width - 180.0),
                );
                ui.end_row();

                ui.label("Model");
                let hint = if model.ai_provider == "anthropic" {
                    "claude-sonnet-4-5"
                } else {
                    "gpt-4o-mini"
                };
                ui.add(
                    egui::TextEdit::singleline(&mut model.ai_model)
                        .hint_text(hint)
                        .desired_width(width - 180.0),
                );
                ui.end_row();

                ui.label("API key");
                ui.add(
                    egui::TextEdit::singleline(&mut model.ai_api_key)
                        .password(true)
                        .hint_text("sk-...")
                        .desired_width(width - 180.0),
                );
                ui.end_row();
            });
        if model.ai_key_from_env {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "ENGINEER_AI_API_KEY is set in the environment and overrides this field.",
            );
        }
        ui.weak("Stored in plaintext in ui_prefs.json on this machine (never in project files). Prefer the ENGINEER_AI_API_KEY env var on shared machines.");
        ui.weak("OpenAI-compatible covers OpenAI, OpenRouter, Ollama, vLLM and similar /chat/completions endpoints.");
        ui.add_space(10.0);
        ui.separator();

        ui.strong("Permissions");
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Confirmation mode");
            let label = match model.ai_permission.as_str() {
                "auto" => "Auto (confirm compile/run)",
                "full" => "Full (allow everything)",
                _ => "Ask (confirm writes)",
            };
            egui::ComboBox::from_id_salt("ai_permission")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut model.ai_permission,
                        "ask".to_string(),
                        "Ask (confirm writes)",
                    );
                    ui.selectable_value(
                        &mut model.ai_permission,
                        "auto".to_string(),
                        "Auto (confirm compile/run)",
                    );
                    ui.selectable_value(
                        &mut model.ai_permission,
                        "full".to_string(),
                        "Full (allow everything)",
                    );
                });
        });
        ui.weak("Reads are always allowed. Writes (joint/motor/program/project changes) ask under Ask; compile/run ask under Ask and Auto. Gated calls pause with an Approve/Deny prompt in the Agent panel.");
    });

    SettingsAction::None
}

fn draw_physics_page(ui: &mut Ui, model: &mut SettingsModel) -> SettingsAction {
    ui.heading("Physics domains");
    ui.weak("A disabled domain is not loaded or stepped, and tools report it as disabled in Settings. Turn off heavy domains (thermal, MCU, electronics) on weak hardware and keep the rest.");
    ui.add_space(6.0);

    let rows: [(&str, &str, &mut bool); 8] = [
        ("Kinematics", "forward kinematics (always available)", &mut model.domains.kinematics),
        ("MuJoCo", "articulated robots and humanoids (M23)", &mut model.domains.mujoco),
        ("Chrono", "gears, powertrains, tracked vehicles (M24)", &mut model.domains.chrono),
        ("Coupling", "Chrono <-> MuJoCo co-simulation (M25)", &mut model.domains.coupling),
        ("Firmware / MCU", "QEMU lockstep firmware (M26)", &mut model.domains.firmware),
        ("Electronics", "ngspice circuits (M27)", &mut model.domains.electronics),
        ("Thermal / EM", "Elmer FEM fields (M27)", &mut model.domains.thermal),
        ("Wear", "Archard wear + reduced EHL (M27)", &mut model.domains.wear),
    ];
    Grid::new("physics_domains_grid")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for (label, hint, enabled) in rows {
                ui.checkbox(enabled, label);
                ui.weak(hint);
                ui.end_row();
            }
        });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Minimal (kinematics only)").clicked() {
            model.domains = DomainToggles::default();
        }
        if ui.button("All on").clicked() {
            model.domains = DomainToggles::all_on();
        }
    });

    ui.add_space(10.0);
    ui.separator();
    ui.strong("MuJoCo");
    ui.weak("Dynamics backend for articulated robots/humanoids. While enabled, joint motion in the viewport is simulated (gravity, inertia, contacts, effort limits) instead of pure FK; sliders and programs still drive the same motor commands.");
    Grid::new("mujoco_settings_grid")
        .num_columns(2)
        .spacing([20.0, 8.0])
        .show(ui, |ui| {
            ui.label("Timestep (s)");
            ui.add(Slider::new(&mut model.mujoco_timestep, 0.0005..=0.016).clamping(egui::SliderClamping::Always));
            ui.end_row();
            ui.label("Solver iterations (0 = engine default)");
            ui.add(Slider::new(&mut model.mujoco_iterations, 1..=200).clamping(egui::SliderClamping::Always).custom_formatter(|n, _range| {
                if (n - 1.0).abs() < 0.5 { "auto".to_string() } else { format!("{n:.0}") }
            }));
            ui.end_row();
        });

    SettingsAction::None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> SettingsModel {
        SettingsModel {
            page: SettingsPage::General,
            search: String::new(),
            mode: ThemeMode::Dark,
            accent_hex: DEFAULT_ACCENT_HEX.to_string(),
            intensity: MonochromeIntensity::Standard,
            use_project_appearance: false,
            editing_project: false,
            density: UiDensity::Standard,
            panel_left: true,
            panel_right: true,
            panel_bottom: true,
            grid_contrast: 1.0,
            selection_outline: 0.6,
            overlay_opacity: 0.85,
            rendering_quality: RenderingQuality::Medium,
            textured_materials: false,
            domains: DomainToggles::default(),
            mujoco_timestep: 0.002,
            mujoco_iterations: 0,
            ai_provider: "openai".to_string(),
            ai_base_url: String::new(),
            ai_model: String::new(),
            ai_api_key: String::new(),
            ai_permission: "ask".to_string(),
            ai_key_from_env: false,
            profiles: vec![],
            profile_name: String::new(),
            selected_profile: None,
        }
    }

    #[test]
    fn reset_page_only_touches_that_page() {
        let mut m = model();
        m.mode = ThemeMode::Light;
        m.density = UiDensity::Compact;
        m.grid_contrast = 0.2;
        m.reset_page(SettingsPage::Graphics);
        assert_eq!(m.grid_contrast, 1.0);
        assert_eq!(m.mode, ThemeMode::Light, "general untouched");
        assert_eq!(m.density, UiDensity::Compact, "layout untouched");
    }

    #[test]
    fn textured_materials_default_off_in_model() {
        assert!(!model().textured_materials);
    }
}
