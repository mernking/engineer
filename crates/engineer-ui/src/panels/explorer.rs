//! Scene Explorer panel — the world hierarchy: robots, links, joints.

use egui::{CollapsingHeader, ScrollArea, Ui};
use engineer_core::Project;

use crate::shell::SelectionView;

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
                    CollapsingHeader::new(&robot.name)
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label("Links");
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

                            ui.add_space(4.0);
                            ui.label("Joints");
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
            }
        });

    picked
}
