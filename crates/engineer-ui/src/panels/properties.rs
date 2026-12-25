//! Properties panel — inspection of the selection plus joint control.
//!
//! Joint sliders edit values owned by the desktop's `JointValues` resource;
//! this panel only reports edits. "Lock" freezes a joint's slider (the value
//! is retained and FK keeps using it), it does not remove the joint.

use std::collections::{HashMap, HashSet};

use egui::{ScrollArea, Slider, Ui};
use engineer_core::{Project, Robot};

use crate::shell::SelectionView;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropertiesOutput {
    /// (key `"{robot}/{joint}"`, new value)
    pub joint_edit: Option<(String, f32)>,
    /// Joint key whose lock state toggles.
    pub lock_toggle: Option<String>,
}

/// Draw the Properties panel.
pub fn draw_properties(
    ui: &mut Ui,
    project: &Project,
    selection: &SelectionView,
    joint_values: &HashMap<String, f32>,
    locks: &HashSet<String>,
) -> PropertiesOutput {
    let mut output = PropertiesOutput::default();

    ScrollArea::vertical()
        .id_salt("properties_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.heading("Properties");
            ui.separator();

            draw_selection(ui, project, selection, joint_values);

            ui.add_space(8.0);
            ui.separator();
            ui.heading("Joint control");
            draw_joint_sliders(ui, project, joint_values, locks, &mut output);
        });

    output
}

fn robot_values(robot: &Robot, joint_values: &HashMap<String, f32>) -> HashMap<String, f32> {
    let prefix = format!("{}/", robot.name);
    joint_values
        .iter()
        .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|j| (j.to_string(), *v)))
        .collect()
}

fn draw_selection(
    ui: &mut Ui,
    project: &Project,
    selection: &SelectionView,
    joint_values: &HashMap<String, f32>,
) {
    let Some(robot_name) = &selection.robot else {
        ui.weak("Nothing selected. Pick a link or joint in Scene Explorer, or click it in the viewport.");
        return;
    };
    let Some(robot) = project.robots.iter().find(|r| &r.name == robot_name) else {
        ui.weak("The selected robot no longer exists.");
        return;
    };

    if let Some(joint_name) = &selection.joint {
        match robot.joint(joint_name) {
            Some(joint) => {
                ui.label(format!("Joint: {}", joint.name));
                ui.label(format!("Type: {}", joint.kind.label()));
                ui.label(format!("{} -> {}", joint.parent, joint.child));
                ui.label(format!(
                    "Axis: {:.2}, {:.2}, {:.2}",
                    joint.axis[0], joint.axis[1], joint.axis[2]
                ));
                match &joint.limit {
                    Some(limit) => {
                        ui.label(format!(
                            "Limits: {:.3} … {:.3} (effort {}, velocity {})",
                            limit.lower, limit.upper, limit.effort, limit.velocity
                        ));
                    }
                    None => {
                        ui.label("Limits: none");
                    }
                }
                if joint.damping != 0.0 || joint.friction != 0.0 {
                    ui.label(format!("Damping {}, friction {}", joint.damping, joint.friction));
                }
            }
            None => {
                ui.weak("Selected joint no longer exists.");
            }
        }
        return;
    }

    let Some(link_name) = &selection.link else {
        ui.label(format!("Robot: {}", robot.name));
        ui.label(format!("{} links, {} joints", robot.links.len(), robot.joints.len()));
        return;
    };
    let Some(link) = robot.link(link_name) else {
        ui.weak("Selected link no longer exists.");
        return;
    };

    ui.label(format!("Link: {}", link.name));
    match robot.parent_joint(&link.name) {
        Some(joint) => {
            ui.label(format!("Parent joint: {} ({})", joint.name, joint.kind.label()));
        }
        None => {
            ui.label("Parent joint: — (root link)");
        }
    }
    for visual in link.draw_visuals() {
        ui.label(visual.geom.describe());
    }
    if let Some(inertial) = &link.inertial {
        ui.label(format!("Mass: {} kg", inertial.mass));
    }

    // World position under current joint values (core FK is pure).
    let values = robot_values(robot, joint_values);
    if let Ok(transforms) = engineer_core::forward_kinematics(robot, &values) {
        if let Some(world) = transforms.get(&link.name) {
            let p = world.transform_point3(glam::Vec3::ZERO);
            ui.label(format!("World position: {:.3}, {:.3}, {:.3} m", p.x, p.y, p.z));
        }
    }
}

fn draw_joint_sliders(
    ui: &mut Ui,
    project: &Project,
    joint_values: &HashMap<String, f32>,
    locks: &HashSet<String>,
    output: &mut PropertiesOutput,
) {
    if project.robots.is_empty() {
        ui.weak("No robots loaded — joint sliders appear here after import.");
        return;
    }

    for robot in &project.robots {
        ui.push_id(format!("joints_{}", robot.name), |ui| {
            if project.robots.len() > 1 {
                ui.label(&robot.name);
            }
            for joint in robot.movable_joints() {
                let key = format!("{}/{}", robot.name, joint.name);
                let locked = locks.contains(&key);
                let mut value = joint_values.get(&key).copied().unwrap_or(0.0);
                let (low, high) = joint.slider_range();
                let suffix = if joint.kind.label() == "prismatic" { " m" } else { " rad" };

                ui.horizontal(|ui| {
                    let mut lock = locked;
                    if ui.checkbox(&mut lock, "Lock").changed() {
                        output.lock_toggle = Some(key.clone());
                    }
                    ui.push_id(key.clone(), |ui| {
                        let slider = Slider::new(&mut value, low..=high)
                            .text(&joint.name)
                            .suffix(suffix);
                        let response = ui.add_enabled(!locked, slider);
                        if response.changed() {
                            output.joint_edit = Some((key.clone(), value));
                        }
                    });
                });
            }
        });
    }
}

