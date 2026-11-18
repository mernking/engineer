use crate::{gen_mesh, Vertex};
use engineer_core::{fk, Geom, World};
use glam::{Mat4, Vec3};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct SceneOptions {
    pub show_grid: bool,
    pub show_axes: bool,
    pub accent_color: [f32; 4],
    pub selected_link: Option<String>,
    pub selected_instance: Option<String>,
    pub hidden_links: HashSet<String>,
    pub grid_extent: f32,
    pub grid_spacing: f32,
    pub model_scale: f32,
}

impl Default for SceneOptions {
    fn default() -> Self {
        Self {
            show_grid: true,
            show_axes: true,
            accent_color: [0.23, 0.51, 0.96, 1.0], // #3B82F6 default accent
            selected_link: None,
            selected_instance: None,
            hidden_links: HashSet::new(),
            grid_extent: 10.0,
            grid_spacing: 0.5,
            model_scale: 1.0,
        }
    }
}

pub fn push_mesh(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    mesh: &[Vertex],
    mesh_indices: &[u32],
    transform: Mat4,
    color: [f32; 4],
) {
    let base = vertices.len() as u32;
    for vertex in mesh {
        let position = transform.transform_point3(Vec3::from(vertex.pos));
        let normal = transform
            .transform_vector3(Vec3::from(vertex.norm))
            .normalize_or_zero();
        vertices.push(Vertex {
            pos: position.into(),
            norm: normal.into(),
            color,
        });
    }
    indices.extend(mesh_indices.iter().map(|index| base + index));
}

/// Generate an engineering floor grid in the XY plane at Z = 0 (Z is UP!).
/// Uses thin quad strips for robust, consistent rendering across all graphics drivers.
pub fn gen_grid(extent: f32, spacing: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let count = (extent / spacing).round() as i32;
    let line_width = (spacing * 0.02).clamp(0.005, 0.04);

    let minor_color = [0.18, 0.19, 0.22, 1.0];
    let major_color = [0.32, 0.34, 0.38, 1.0];
    let x_axis_color = [0.80, 0.25, 0.25, 1.0]; // Red for X
    let y_axis_color = [0.25, 0.80, 0.30, 1.0]; // Green for Y

    // Solid base plate under the grid in dark CAD tone.
    // The slab sits below the Z = 0 ground plane (surface exactly at Z = 0) so
    // imported models resting on the plane are not clipped by it.
    let (base_verts, base_indices) = gen_mesh(&Geom::Box {
        size: [extent * 1.5, extent * 1.5, 0.12],
    }, 1.0);
    push_mesh(
        &mut vertices,
        &mut indices,
        &base_verts,
        &base_indices,
        Mat4::from_translation(Vec3::new(0.0, 0.0, -0.06)),
        [0.08, 0.09, 0.10, 1.0],
    );

    let (seg_box, seg_idx) = gen_mesh(&Geom::Box {
        size: [1.0, 1.0, 0.002],
    }, 1.0);

    for i in -(count / 2)..=(count / 2) {
        let coord = i as f32 * spacing;
        let is_origin = i == 0;
        let is_major = i % 5 == 0;

        // Lines parallel to Y (varying X)
        let color_y = if is_origin {
            y_axis_color
        } else if is_major {
            major_color
        } else {
            minor_color
        };

        let tf_y = Mat4::from_scale_rotation_translation(
            Vec3::new(line_width, extent, 1.0),
            glam::Quat::IDENTITY,
            // Grid lines sit just above the Z = 0 floor surface so they do not
            // clip into models resting on the plane.
            Vec3::new(coord, 0.0, 0.002),
        );
        push_mesh(&mut vertices, &mut indices, &seg_box, &seg_idx, tf_y, color_y);

        // Lines parallel to X (varying Y)
        let color_x = if is_origin {
            x_axis_color
        } else if is_major {
            major_color
        } else {
            minor_color
        };

        let tf_x = Mat4::from_scale_rotation_translation(
            Vec3::new(extent, line_width, 1.0),
            glam::Quat::IDENTITY,
            Vec3::new(0.0, coord, 0.002),
        );
        push_mesh(&mut vertices, &mut indices, &seg_box, &seg_idx, tf_x, color_x);
    }

    (vertices, indices)
}

/// Generate 3D orientation axis indicators with Z pointing UP!
/// Professional CAD-style gizmo: thin shafts with cone arrowheads, rendered
/// thin so it never overwhelms the model. Caller should draw this with depth
/// writes disabled so it always sits on top of the geometry.
/// Red = +X, Green = +Y, Blue = +Z (vertical!)
pub fn gen_axes(length: f32, radius: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let (cyl_verts, cyl_idx) = gen_mesh(&Geom::Cylinder { radius, length }, 1.0);
    // Cone arrowhead: shorter than shaft, flared at the tip.
    let (cone_verts, cone_idx) = gen_mesh(&Geom::Cylinder {
        radius: radius * 2.6,
        length: length * 0.28,
    }, 1.0);

    // X axis (Red) pointing along +X
    let rot_x = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let shaft_x = Mat4::from_rotation_translation(rot_x, Vec3::new(length * 0.5, 0.0, 0.0));
    push_mesh(&mut vertices, &mut indices, &cyl_verts, &cyl_idx, shaft_x, [0.95, 0.25, 0.2, 1.0]);
    let head_x = Mat4::from_rotation_translation(
        rot_x,
        Vec3::new(length * 0.86, 0.0, 0.0),
    );
    push_mesh(&mut vertices, &mut indices, &cone_verts, &cone_idx, head_x, [0.95, 0.25, 0.2, 1.0]);

    // Y axis (Green) pointing along +Y
    let rot_y = glam::Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let shaft_y = Mat4::from_rotation_translation(rot_y, Vec3::new(0.0, length * 0.5, 0.0));
    push_mesh(&mut vertices, &mut indices, &cyl_verts, &cyl_idx, shaft_y, [0.2, 0.9, 0.25, 1.0]);
    let head_y = Mat4::from_rotation_translation(
        rot_y,
        Vec3::new(0.0, length * 0.86, 0.0),
    );
    push_mesh(&mut vertices, &mut indices, &cone_verts, &cone_idx, head_y, [0.2, 0.9, 0.25, 1.0]);

    // Z axis (Blue) pointing along +Z (vertical UP!)
    let shaft_z = Mat4::from_translation(Vec3::new(0.0, 0.0, length * 0.5));
    push_mesh(&mut vertices, &mut indices, &cyl_verts, &cyl_idx, shaft_z, [0.25, 0.5, 0.95, 1.0]);
    let head_z = Mat4::from_translation(Vec3::new(0.0, 0.0, length * 0.86));
    push_mesh(&mut vertices, &mut indices, &cone_verts, &cone_idx, head_z, [0.25, 0.5, 0.95, 1.0]);

    // Small origin sphere
    let (sph_verts, sph_idx) = gen_mesh(&Geom::Sphere { radius: radius * 1.4 }, 1.0);
    push_mesh(&mut vertices, &mut indices, &sph_verts, &sph_idx, Mat4::IDENTITY, [0.9, 0.9, 0.92, 1.0]);

    (vertices, indices)
}

pub fn build_scene(world: &World, options: &SceneOptions) -> (Vec<Vertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    if options.show_grid {
        let (grid_verts, grid_idx) = gen_grid(options.grid_extent, options.grid_spacing);
        let base = vertices.len() as u32;
        vertices.extend(grid_verts);
        indices.extend(grid_idx.iter().map(|i| base + i));
    }

    let scale = options.model_scale.max(1e-4);
    let scale_mat = Mat4::from_scale(Vec3::splat(scale));

    for inst in &world.robot_instances {
        let transforms = fk(&inst.robot);
        let offset = Mat4::from_translation(Vec3::from(inst.position));
        let is_selected_instance = options.selected_instance.as_deref() == Some(inst.name.as_str());
        for link in &inst.robot.links {
            if options.hidden_links.contains(&link.name) {
                continue; // Link is toggled hidden via eye icon in browser
            }
            let base_tf = transforms.get(&link.name).copied().unwrap_or(Mat4::IDENTITY);
            let is_selected = options.selected_link.as_deref() == Some(link.name.as_str());

            for visual in &link.visuals {
                let (mesh_verts, mesh_idx) = gen_mesh(&visual.geom, scale);
                // Highlight either the selected link or any link of the selected instance.
                let highlighted = is_selected || is_selected_instance;
                let color = if highlighted {
                    options.accent_color
                } else {
                    visual.color
                };
                let origin = Mat4::from_rotation_translation(
                    visual.origin_r_quat(),
                    visual.origin_t_vec(),
                );
                let full_tf = scale_mat * (offset * base_tf * origin);
                push_mesh(
                    &mut vertices,
                    &mut indices,
                    &mesh_verts,
                    &mesh_idx,
                    full_tf,
                    color,
                );
            }
            // Links with no visuals (common in exported URDFs) still get a
            // visible placeholder box so the robot structure is never empty.
            // Fixed 0.2m box: model_scale is applied once by full_tf below,
            // so do NOT size the box by model_scale or it gets double-scaled.
            if link.visuals.is_empty() {
                let (box_verts, box_idx) = gen_mesh(&Geom::Box { size: [0.2, 0.2, 0.2] }, 1.0);
                let full_tf = scale_mat * (offset * base_tf);
                push_mesh(
                    &mut vertices,
                    &mut indices,
                    &box_verts,
                    &box_idx,
                    full_tf,
                    [0.5, 0.52, 0.55, 1.0],
                );
            }
        }
    }

    for object in &world.objects {
        // Fixed 0.3m box: model_scale is applied once by the transform below,
        // so do NOT size the box by model_scale or it gets double-scaled.
        let (obj_verts, obj_idx) = gen_mesh(&Geom::Box { size: [0.3, 0.3, 0.3] }, 1.0);
        let transform = Mat4::from_translation(Vec3::from(object.position) * scale);
        let is_selected = options.selected_link.as_deref() == Some(object.id.as_str());
        let color = if is_selected {
            options.accent_color
        } else {
            [0.55, 0.55, 0.58, 1.0]
        };
        push_mesh(&mut vertices, &mut indices, &obj_verts, &obj_idx, transform, color);
    }

    (vertices, indices)
}

/// Build the axis gizmo vertices (Z up, red=X, green=Y, blue=Z). Render this
/// with depth writes disabled so it always sits on top of the scene.
pub fn build_axes(options: &SceneOptions) -> (Vec<Vertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    if options.show_axes {
        let (axes_verts, axes_idx) = gen_axes(0.7, 0.006);
        let base = vertices.len() as u32;
        vertices.extend(axes_verts);
        indices.extend(axes_idx.iter().map(|i| base + i));
    }
    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engineer_core::parse_urdf;

    #[test]
    fn test_gen_grid_z_up() {
        let (verts, idx) = gen_grid(10.0, 1.0);
        assert!(!verts.is_empty(), "Grid should generate vertices");
        assert!(!idx.is_empty(), "Grid should generate indices");
        // Grid lines lie on the Z = 0 ground plane; the floor slab sits below it.
        let mut surface_verts = 0usize;
        for v in &verts {
            assert!(
                v.pos[2] <= 0.05,
                "Nothing should sit above the ground plane (z={})",
                v.pos[2]
            );
            if v.pos[2].abs() < 0.02 {
                surface_verts += 1;
            }
        }
        assert!(
            surface_verts > 0,
            "Grid lines must lie on the Z = 0 plane"
        );
    }

    #[test]
    fn test_gen_axes_z_up() {
        let (verts, idx) = gen_axes(1.0, 0.02);
        assert!(!verts.is_empty());
        assert!(!idx.is_empty());
        // Z axis is Blue and must extend vertically along +Z!
        let has_blue_up = verts.iter().any(|v| {
            v.color[2] > 0.8 && v.color[0] < 0.3 && v.pos[2] > 0.5
        });
        assert!(has_blue_up, "Blue axis (+Z) must point vertically UP!");
    }

    #[test]
    fn test_build_scene_model_scale() {
        let urdf = r#"<?xml version="1.0"?>
<robot name="arm">
  <link name="base">
    <visual>
      <geometry><box size="1.0 1.0 1.0"/></geometry>
    </visual>
  </link>
</robot>"#;
        let robot = parse_urdf(urdf).expect("parse");
        let mut world = World::new();
        world.add_robot(robot);

        let opt_1x = SceneOptions { model_scale: 1.0, show_grid: false, show_axes: false, ..Default::default() };
        let (v1, _) = build_scene(&world, &opt_1x);
        let max_z1 = v1.iter().map(|v| v.pos[2].abs()).fold(0.0f32, f32::max);

        let opt_10x = SceneOptions { model_scale: 10.0, show_grid: false, show_axes: false, ..Default::default() };
        let (v10, _) = build_scene(&world, &opt_10x);
        let max_z10 = v10.iter().map(|v| v.pos[2].abs()).fold(0.0f32, f32::max);

        assert!((max_z10 - max_z1 * 10.0).abs() < 1e-3, "Model scale must scale vertices");
    }

    #[test]
    fn test_build_scene_hidden_links() {
        let urdf = r#"<?xml version="1.0"?>
<robot name="arm">
  <link name="link_a">
    <visual><geometry><box size="1.0 1.0 1.0"/></geometry></visual>
  </link>
  <link name="link_b">
    <visual><geometry><box size="1.0 1.0 1.0"/></geometry></visual>
  </link>
</robot>"#;
        let robot = parse_urdf(urdf).expect("parse");
        let mut world = World::new();
        world.add_robot(robot);

        let mut hidden = HashSet::new();
        hidden.insert("link_a".into());
        let opt = SceneOptions { hidden_links: hidden, show_grid: false, show_axes: false, ..Default::default() };
        let (v, _) = build_scene(&world, &opt);
        // Only link_b (24 vertices) should be present
        assert_eq!(v.len(), 24);
    }
}
