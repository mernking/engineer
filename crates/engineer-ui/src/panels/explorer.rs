//! Scene Explorer panel — the world hierarchy: robots (folders), links, joints.
//!
//! Each imported URDF is a folder containing its links and joints, like a
//! file-manager tree. The folder glyph is painted (not a font glyph, which
//! the bundled font may lack).

use egui::{CollapsingHeader, Color32, CornerRadius, Rect, ScrollArea, Ui};
use engineer_core::Project;

use crate::shell::SelectionView;

/// Small folder icon drawn with the painter (accent-tinted).
fn draw_folder_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 14.0), egui::Sense::hover());
    let color = ui.visuals().selection.stroke.color;
    let origin = rect.min;
    let painter = ui.painter();
    // Tab
    painter.rect_filled(
        Rect::from_min_max(origin + egui::vec2(1.0, 1.0), origin + egui::vec2(7.0, 4.0)),
        CornerRadius::same(1),
        color,
    );
    // Body
    painter.rect_filled(
        Rect::from_min_size(origin + egui::vec2(0.0, 3.0), egui::vec2(15.0, 10.0)),
        CornerRadius::same(2),
        color,
    );
    // Inner shadow so the folder reads as a container, not a block.
    let inner = Rect::from_min_size(origin + egui::vec2(2.0, 6.0), egui::vec2(11.0, 5.0));
    painter.rect_filled(inner, CornerRadius::same(1), Color32::from_black_alpha(60));
}

/// Draw the Scene Explorer. Returns a selection when the user clicks a row.
pub fn draw_explorer(ui: &mut Ui, project: &Project, selection: &SelectionView) -> Option<SelectionView> {
    let mut picked: Option<SelectionView> = None;

    ScrollArea::vertical()
        .id_salt("explorer_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.heading("World");
            ui.separator();

            if project.robots.is_empty() {
                ui.label("No robots yet.");
                ui.weak("Use File > Open URDF... or File > Load Sample Robot.");
                return;
            }

            for robot in &project.robots {
                ui.push_id(robot.name.clone(), |ui| {
                    ui.horizontal(|ui| {
                        draw_folder_icon(ui);
                        CollapsingHeader::new(&robot.name)
                            .default_open(true)
                            .show(ui, |ui| {
                            // Links and Joints are each collapsible so a
                            // robot with many joints stays compact.
                            CollapsingHeader::new(format!("Links ({})", robot.links.len()))
                                .default_open(true)
                                .show(ui, |ui| {
                            for link in &robot.links {
                                let is_selected = selection.robot.as_deref() == Some(robot.name.as_str())
                                    && selection.link.as_deref() == Some(link.name.as_str())
                                    && selection.joint.is_none();
                                if ui.selectable_label(is_selected, &link.name).clicked() {
                                    picked = Some(SelectionView {
                                        robot: Some(robot.name.clone()),
                                        link: Some(link.name.clone()),
                                        joint: None,
                                    });
                                }
                            }
                                });

                            ui.add_space(4.0);
                            CollapsingHeader::new(format!("Joints ({})", robot.joints.len()))
                                .default_open(true)
                                .show(ui, |ui| {
                            for joint in &robot.joints {
                                let is_selected = selection.robot.as_deref() == Some(robot.name.as_str())
                                    && selection.joint.as_deref() == Some(joint.name.as_str());
                                let label = format!("{} ({})", joint.name, joint.kind.label());
                                if ui.selectable_label(is_selected, label).clicked() {
                                    picked = Some(SelectionView {
                                        robot: Some(robot.name.clone()),
                                        link: Some(joint.child.clone()),
                                        joint: Some(joint.name.clone()),
                                    });
                                }
                            }
                                });
                            });
                    });
                });
            }
        });

    picked
}
