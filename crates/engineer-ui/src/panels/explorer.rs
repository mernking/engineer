//! Scene Explorer panel — the world hierarchy: robots (folders), links,
//! joints, and per-robot controllers.
//!
//! Each imported URDF is a folder containing its links, joints, and
//! controllers (files under `programs/controllers/<robot>/`), like a
//! file-manager tree. Right-click a robot for Webots-style actions
//! (create controller, rename, export, delete); right-click a
//! controller to open / open externally / rename / delete it.
//!
//! Icons are painter-drawn equivalents of the Lucide icon set (ISC
//! license; reference SVGs + license in `assets/icons/`): `link` for
//! links, `axis-3d` for joints, `cpu` for controllers. No font glyphs
//! or emoji — everything is vector shapes.

use egui::{
    CollapsingHeader, Color32, CornerRadius, Pos2, Rect, ScrollArea, Shape, Stroke, StrokeKind, Ui,
};
use engineer_core::Project;

use crate::shell::SelectionView;

/// Actions requested from the Scene Explorer (desktop executes them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExplorerAction {
    /// Open the Create Controller wizard for this robot.
    CreateController(String),
    RenameRobot(String),
    DeleteRobot(String),
    ExportRobot(String),
    /// Open a controller file (program-relative path) in the editor.
    OpenController(String),
    /// Open a controller file in the user's external editor.
    OpenControllerExternal(String),
    RenameController(String),
    DeleteController(String),
}

// ---------------------------------------------------------------------------
// Icons (Lucide-derived painter shapes, 24x24 grid mapped into 16px)
// ---------------------------------------------------------------------------

fn icon_rect(ui: &mut Ui) -> Rect {
    ui.allocate_exact_size(egui::vec2(16.0, 14.0), egui::Sense::hover())
        .0
}

fn pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    rect.min + egui::vec2(x / 24.0 * rect.width(), y / 24.0 * rect.height())
}

fn stroke(ui: &Ui) -> Stroke {
    Stroke::new(1.4, ui.visuals().weak_text_color())
}

/// Small folder icon drawn with the painter (accent-tinted).
fn draw_folder_icon(ui: &mut Ui) {
    let rect = icon_rect(ui);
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

/// Lucide `link`: two chain links (rounded rects rotated 45°).
fn draw_link_icon(ui: &mut Ui) {
    let rect = icon_rect(ui);
    let stroke = stroke(ui);
    let painter = ui.painter();
    for (cx, cy) in [(9.0f32, 15.0f32), (15.0, 9.0)] {
        let (hw, hh) = (4.6f32, 2.9f32);
        let angle = -45f32.to_radians();
        let (sin, cos) = angle.sin_cos();
        let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
            .iter()
            .map(|&(dx, dy)| pt(rect, cx + dx * cos - dy * sin, cy + dx * sin + dy * cos))
            .chain(std::iter::once(pt(rect, cx - hw * cos + hh * sin, cy - hw * sin - hh * cos)))
            .collect::<Vec<_>>();
        painter.add(Shape::line(corners, stroke));
    }
}

/// Lucide `axis-3d`: joint axes meeting at a corner, diagonal with tick.
fn draw_joint_icon(ui: &mut Ui) {
    let rect = icon_rect(ui);
    let stroke = stroke(ui);
    let painter = ui.painter();
    let polyline = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(x, y)| pt(rect, x, y)).collect::<Vec<_>>(),
            stroke,
        ));
    };
    polyline(&[(4.0, 4.0), (4.0, 19.0), (5.5, 20.0), (20.0, 20.0)]);
    polyline(&[(6.0, 18.0), (13.8, 10.2), (15.0, 9.0)]);
    polyline(&[(9.0, 15.0), (10.5, 13.5)]);
    polyline(&[(12.6, 8.7), (15.0, 9.0), (14.7, 11.4)]);
}

/// Lucide `cpu`: chip outline, inner square, and pins.
fn draw_controller_icon(ui: &mut Ui) {
    let rect = icon_rect(ui);
    let stroke = stroke(ui);
    let painter = ui.painter();
    let rrect = |x: f32, y: f32, w: f32, h: f32, r: u8| {
        painter.rect_stroke(
            Rect::from_min_max(pt(rect, x, y), pt(rect, x + w, y + h)),
            CornerRadius::same(r),
            stroke,
            StrokeKind::Inside,
        );
    };
    rrect(4.0, 4.0, 16.0, 16.0, 2);
    rrect(8.0, 8.0, 8.0, 8.0, 1);
    for pin in [7.0f32, 12.0, 17.0] {
        painter.line_segment([pt(rect, pin, 2.0), pt(rect, pin, 4.0)], stroke);
        painter.line_segment([pt(rect, pin, 20.0), pt(rect, pin, 22.0)], stroke);
        painter.line_segment([pt(rect, 2.0, pin), pt(rect, 4.0, pin)], stroke);
        painter.line_segment([pt(rect, 20.0, pin), pt(rect, 22.0, pin)], stroke);
    }
}

fn file_display_name(rel_path: &str) -> String {
    std::path::Path::new(rel_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel_path.to_string())
}

/// Draw the Scene Explorer. Returns (selection, action) requested this
/// frame. `controllers` maps robot name -> program-relative controller
/// paths; `active_program` is the currently open editor file (if any).
pub fn draw_explorer(
    ui: &mut Ui,
    project: &Project,
    selection: &SelectionView,
    controllers: &[(String, Vec<String>)],
    active_program: &str,
) -> (Option<SelectionView>, Option<ExplorerAction>) {
    let mut picked: Option<SelectionView> = None;
    let mut action: Option<ExplorerAction> = None;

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
                    let robot_controllers: &[String] = controllers
                        .iter()
                        .find(|(name, _)| name == &robot.name)
                        .map(|(_, files)| files.as_slice())
                        .unwrap_or(&[]);

                    // Robot header (folder icon + name); right-click menu
                    // is attached to the whole header row response.
                    let collapse_id = ui.make_persistent_id(("robot_collapse", &robot.name));
                    let state =
                        egui::collapsing_header::CollapsingState::load_with_default_open(
                            ui.ctx(),
                            collapse_id,
                            true,
                        );
                    let (_toggle, header_inner, _body) = state
                        .show_header(ui, |ui| {
                            draw_folder_icon(ui);
                            ui.label(&robot.name);
                        })
                        .body(|ui| {
                            // --- Links (collapsible, Lucide link icon) ---
                            ui.horizontal(|ui| {
                                draw_link_icon(ui);
                                CollapsingHeader::new(format!(
                                    "Links ({})",
                                    robot.links.len()
                                ))
                                .default_open(true)
                                .show(ui, |ui| {
                                    for link in &robot.links {
                                        ui.horizontal(|ui| {
                                            draw_link_icon(ui);
                                            let is_selected = selection.robot.as_deref()
                                                == Some(robot.name.as_str())
                                                && selection.link.as_deref()
                                                    == Some(link.name.as_str())
                                                && selection.joint.is_none();
                                            if ui
                                                .selectable_label(is_selected, &link.name)
                                                .clicked()
                                            {
                                                picked = Some(SelectionView {
                                                    robot: Some(robot.name.clone()),
                                                    link: Some(link.name.clone()),
                                                    joint: None,
                                                });
                                            }
                                        });
                                    }
                                });
                            });

                            ui.add_space(4.0);

                            // --- Joints (collapsible, Lucide axis-3d icon) ---
                            ui.horizontal(|ui| {
                                draw_joint_icon(ui);
                                CollapsingHeader::new(format!(
                                    "Joints ({})",
                                    robot.joints.len()
                                ))
                                .default_open(true)
                                .show(ui, |ui| {
                                    for joint in &robot.joints {
                                        ui.horizontal(|ui| {
                                            draw_joint_icon(ui);
                                            let is_selected = selection.robot.as_deref()
                                                == Some(robot.name.as_str())
                                                && selection.joint.as_deref()
                                                    == Some(joint.name.as_str());
                                            let label = format!(
                                                "{} ({})",
                                                joint.name,
                                                joint.kind.label()
                                            );
                                            if ui
                                                .selectable_label(is_selected, label)
                                                .clicked()
                                            {
                                                picked = Some(SelectionView {
                                                    robot: Some(robot.name.clone()),
                                                    link: Some(joint.child.clone()),
                                                    joint: Some(joint.name.clone()),
                                                });
                                            }
                                        });
                                    }
                                });
                            });

                            ui.add_space(4.0);

                            // --- Controllers (collapsible, Lucide cpu icon) ---
                            ui.horizontal(|ui| {
                                draw_controller_icon(ui);
                                CollapsingHeader::new(format!(
                                    "Controllers ({})",
                                    robot_controllers.len()
                                ))
                                .default_open(true)
                                .show(ui, |ui| {
                                    if robot_controllers.is_empty() {
                                        ui.weak(
                                            "No controllers yet. Right-click the robot to create one.",
                                        );
                                    }
                                    for rel in robot_controllers {
                                        ui.horizontal(|ui| {
                                            draw_controller_icon(ui);
                                            let resp = ui.selectable_label(
                                                active_program == rel.as_str(),
                                                file_display_name(rel),
                                            );
                                            if resp.clicked() {
                                                action = Some(ExplorerAction::OpenController(
                                                    rel.clone(),
                                                ));
                                            }
                                            let rel_for_menu = rel.clone();
                                            resp.context_menu(|ui| {
                                                if ui.button("Open").clicked() {
                                                    action = Some(
                                                        ExplorerAction::OpenController(
                                                            rel_for_menu.clone(),
                                                        ),
                                                    );
                                                    ui.close();
                                                }
                                                if ui.button("Open externally...").clicked() {
                                                    action = Some(
                                                        ExplorerAction::OpenControllerExternal(
                                                            rel_for_menu.clone(),
                                                        ),
                                                    );
                                                    ui.close();
                                                }
                                                if ui.button("Rename...").clicked() {
                                                    action = Some(ExplorerAction::RenameController(
                                                        rel_for_menu.clone(),
                                                    ));
                                                    ui.close();
                                                }
                                                ui.separator();
                                                if ui
                                                    .button(
                                                        egui::RichText::new("Delete")
                                                            .color(ui.visuals().warn_fg_color),
                                                    )
                                                    .clicked()
                                                {
                                                    action = Some(ExplorerAction::DeleteController(
                                                        rel_for_menu,
                                                    ));
                                                    ui.close();
                                                }
                                            });
                                        });
                                    }
                                });
                            });
                        });

                    // Robot right-click menu (Webots-style).
                    let robot_name = robot.name.clone();
                    header_inner.response.context_menu(|ui| {
                        if ui.button("Create controller...").clicked() {
                            action = Some(ExplorerAction::CreateController(robot_name.clone()));
                            ui.close();
                        }
                        if ui.button("Rename robot...").clicked() {
                            action = Some(ExplorerAction::RenameRobot(robot_name.clone()));
                            ui.close();
                        }
                        if ui.button("Export robot as URDF...").clicked() {
                            action = Some(ExplorerAction::ExportRobot(robot_name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .button(
                                egui::RichText::new("Delete robot")
                                    .color(ui.visuals().warn_fg_color),
                            )
                            .clicked()
                        {
                            action = Some(ExplorerAction::DeleteRobot(robot_name.clone()));
                            ui.close();
                        }
                    });
                });
            }
        });

    (picked, action)
}
