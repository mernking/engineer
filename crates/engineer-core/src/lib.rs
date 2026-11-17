use glam::{Mat4, Quat, Vec3};
use roxmltree::Document;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ---------- geometry ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Geom {
    Box { size: [f32; 3] },
    Cylinder { radius: f32, length: f32 },
    Sphere { radius: f32 },
    Mesh {
        filename: String,
        #[serde(default = "default_mesh_scale")]
        scale: [f32; 3],
    },
}

fn default_mesh_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Visual { pub origin_t: [f32;3], pub origin_r: [f32;4], pub geom: Geom, pub color: [f32;4] }
impl Visual {
    pub fn origin_t_vec(&self) -> Vec3 { Vec3::from(self.origin_t) }
    pub fn origin_r_quat(&self) -> Quat { Quat::from_xyzw(self.origin_r[0], self.origin_r[1], self.origin_r[2], self.origin_r[3]) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Link { pub name: String, pub visuals: Vec<Visual> }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Joint { pub name: String, pub joint_type: String, pub parent: String, pub child: String,
    pub origin_t: [f32;3], pub origin_r: [f32;4], pub axis: [f32;3], pub lower: f32, pub upper: f32 }

impl Joint {
    pub fn origin_t_vec(&self) -> Vec3 { Vec3::from(self.origin_t) }
    pub fn origin_r_quat(&self) -> Quat { Quat::from_xyzw(self.origin_r[0], self.origin_r[1], self.origin_r[2], self.origin_r[3]) }
    pub fn axis_vec(&self) -> Vec3 { Vec3::from(self.axis) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sensor { pub name: String, pub kind: String, pub sampling_hz: f32, pub last_value: f32 }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Robot { pub name: String, pub links: Vec<Link>, pub joints: Vec<Joint>,
    #[serde(skip)] pub link_index: HashMap<String, usize>,
    #[serde(skip)] pub joint_index: HashMap<String, usize>,
    pub joint_values: Vec<f32>,
    #[serde(default)] pub sensors: Vec<Sensor> }

impl Robot {
    pub fn rebuild_indices(&mut self) {
        self.link_index.clear(); self.joint_index.clear();
        for (i,l) in self.links.iter().enumerate() { self.link_index.insert(l.name.clone(), i); }
        for (i,j) in self.joints.iter().enumerate() { self.joint_index.insert(j.name.clone(), i); }
        if self.joint_values.len() != self.joints.len() { self.joint_values = vec![0.0; self.joints.len()]; }
    }
}

// ---------- parsing ----------
fn parse_vec3(s: &str) -> Vec3 {
    let p: Vec<f32> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if p.len() >= 3 { Vec3::new(p[0], p[1], p[2]) } else { Vec3::ZERO }
}
fn parse_quat_rpy(s: &str) -> Quat {
    let p: Vec<f32> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if p.len() >= 3 { Quat::from_euler(glam::EulerRot::XYZ, p[0], p[1], p[2]) } else { Quat::IDENTITY }
}
fn parse_color(elem: roxmltree::Node) -> [f32; 4] {
    if let Some(m) = elem.children().find(|n| n.has_tag_name("material")) {
        if let Some(c) = m.children().find(|n| n.has_tag_name("color")) {
            if let Some(a) = c.attribute("rgba") {
                let p: Vec<f32> = a.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if p.len() >= 4 { return [p[0], p[1], p[2], p[3]]; }
                if p.len() == 3 { return [p[0], p[1], p[2], 1.0]; }
            }
        }
    }
    [0.7, 0.7, 0.7, 1.0]
}
fn parse_geom(geom: roxmltree::Node, base_path: Option<&str>) -> Option<Geom> {
    for c in geom.children() {
        if c.has_tag_name("box") {
            if let Some(s) = c.attribute("size") {
                let v = parse_vec3(s);
                return Some(Geom::Box { size: [v.x, v.y, v.z] });
            }
        } else if c.has_tag_name("cylinder") {
            let r = c.attribute("radius").and_then(|x| x.parse().ok()).unwrap_or(0.05);
            let l = c.attribute("length").and_then(|x| x.parse().ok()).unwrap_or(0.1);
            return Some(Geom::Cylinder { radius: r, length: l });
        } else if c.has_tag_name("sphere") {
            let r = c.attribute("radius").and_then(|x| x.parse().ok()).unwrap_or(0.05);
            return Some(Geom::Sphere { radius: r });
        } else if c.has_tag_name("mesh") {
            if let Some(f) = c.attribute("filename") {
                let resolved = resolve_mesh_path(f, base_path);
                let scale = c.attribute("scale").map(parse_vec3).unwrap_or(Vec3::ONE);
                return Some(Geom::Mesh {
                    filename: resolved,
                    scale: [scale.x, scale.y, scale.z],
                });
            }
        }
    }
    None
}

fn find_case_insensitive(path: &std::path::Path) -> Option<std::path::PathBuf> {
    if path.exists() {
        return Some(path.to_path_buf());
    }
    let parent = path.parent()?;
    let file_name = path.file_name()?.to_string_lossy().to_lowercase();
    let entries = std::fs::read_dir(parent).ok()?;
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().to_lowercase() == file_name {
            return Some(entry.path());
        }
    }
    None
}

fn resolve_mesh_path(filename: &str, base_path: Option<&str>) -> String {
    let stripped = filename
        .strip_prefix("file://")
        .or_else(|| filename.strip_prefix("file:"))
        .unwrap_or(filename);

    let (pkg_name, pkg_subpath) = if let Some(pkg_str) = stripped.strip_prefix("package://") {
        if let Some((pkg, rest)) = pkg_str.split_once('/') {
            (Some(pkg), rest)
        } else {
            (Some(pkg_str), "")
        }
    } else {
        (None, stripped)
    };

    if let Some(base) = base_path {
        let urdf_dir = std::path::Path::new(base);
        let mut candidates = Vec::new();

        let p_abs = std::path::Path::new(stripped);
        if p_abs.is_absolute() {
            candidates.push(p_abs.to_path_buf());
        }

        // Direct relative to URDF dir
        candidates.push(urdf_dir.join(pkg_subpath));
        candidates.push(urdf_dir.join(stripped));

        // Relative to parent of URDF dir (e.g. urdf/../meshes/...)
        if let Some(parent) = urdf_dir.parent() {
            candidates.push(parent.join(pkg_subpath));
            if let Some(pkg) = pkg_name {
                candidates.push(parent.join(pkg).join(pkg_subpath));
            }
        }

        // Relative to grandparent (e.g. urdf/robot/../../meshes/...)
        if let Some(gp) = urdf_dir.parent().and_then(|p| p.parent()) {
            candidates.push(gp.join(pkg_subpath));
            if let Some(pkg) = pkg_name {
                candidates.push(gp.join(pkg).join(pkg_subpath));
            }
        }

        for c in &candidates {
            if c.exists() {
                return c.to_string_lossy().to_string();
            }
            if let Some(found) = find_case_insensitive(c) {
                return found.to_string_lossy().to_string();
            }
        }

        return urdf_dir.join(pkg_subpath).to_string_lossy().to_string();
    }

    stripped.to_string()
}

pub fn parse_urdf_with_base(xml: &str, base_path: Option<&str>) -> Result<Robot, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("robot") { return Err("not a robot".into()); }
    let name = root.attribute("name").unwrap_or("robot").to_string();
    let mut links = Vec::new();
    for l in root.children().filter(|n| n.has_tag_name("link")) {
        let lname = l.attribute("name").unwrap_or("link").to_string();
        let mut visuals = Vec::new();
        for v in l.children().filter(|n| n.has_tag_name("visual")) {
            let (ot, orr) = if let Some(o) = v.children().find(|n| n.has_tag_name("origin")) {
                (parse_vec3(o.attribute("xyz").unwrap_or("0 0 0")),
                 parse_quat_rpy(o.attribute("rpy").unwrap_or("0 0 0")))
            } else { (Vec3::ZERO, Quat::IDENTITY) };
            if let Some(g) = v.children().find(|n| n.has_tag_name("geometry")) {
                if let Some(geom) = parse_geom(g, base_path) {
                    let q = orr; let t = ot;
                    visuals.push(Visual { origin_t: [t.x,t.y,t.z], origin_r: [q.x,q.y,q.z,q.w], geom, color: parse_color(v) });
                }
            }
        }
        if visuals.is_empty() {
            // Collision fallback so links without explicit <visual> are still visible
            for c in l.children().filter(|n| n.has_tag_name("collision")) {
                let (ot, orr) = if let Some(o) = c.children().find(|n| n.has_tag_name("origin")) {
                    (parse_vec3(o.attribute("xyz").unwrap_or("0 0 0")),
                     parse_quat_rpy(o.attribute("rpy").unwrap_or("0 0 0")))
                } else { (Vec3::ZERO, Quat::IDENTITY) };
                if let Some(g) = c.children().find(|n| n.has_tag_name("geometry")) {
                    if let Some(geom) = parse_geom(g, base_path) {
                        let q = orr; let t = ot;
                        visuals.push(Visual {
                            origin_t: [t.x, t.y, t.z],
                            origin_r: [q.x, q.y, q.z, q.w],
                            geom,
                            color: [0.65, 0.65, 0.68, 1.0],
                        });
                    }
                }
            }
        }
        links.push(Link { name: lname, visuals });
    }
    let mut joints = Vec::new();
    for j in root.children().filter(|n| n.has_tag_name("joint")) {
        let jname = j.attribute("name").unwrap_or("joint").to_string();
        let jtype = j.attribute("type").unwrap_or("fixed").to_string();
        let parent = j.children().find(|n| n.has_tag_name("parent")).and_then(|n| n.attribute("link")).unwrap_or("").to_string();
        let child = j.children().find(|n| n.has_tag_name("child")).and_then(|n| n.attribute("link")).unwrap_or("").to_string();
        let (ot, orr) = if let Some(o) = j.children().find(|n| n.has_tag_name("origin")) {
            (parse_vec3(o.attribute("xyz").unwrap_or("0 0 0")),
             parse_quat_rpy(o.attribute("rpy").unwrap_or("0 0 0")))
        } else { (Vec3::ZERO, Quat::IDENTITY) };
        let axis = j.children().find(|n| n.has_tag_name("axis"))
            .and_then(|n| n.attribute("xyz")).map(parse_vec3).unwrap_or(Vec3::X);
        let axis = if axis.length() > 1e-6 { axis.normalize() } else { Vec3::X };
        let (lower, upper) = if let Some(l) = j.children().find(|n| n.has_tag_name("limit")) {
            (l.attribute("lower").and_then(|x| x.parse().ok()).unwrap_or(-3.14),
             l.attribute("upper").and_then(|x| x.parse().ok()).unwrap_or(3.14))
        } else { (-3.14, 3.14) };
        let q = orr; let t = ot;
        joints.push(Joint { name: jname, joint_type: jtype, parent, child,
            origin_t: [t.x,t.y,t.z], origin_r: [q.x,q.y,q.z,q.w], axis: [axis.x,axis.y,axis.z], lower, upper });
    }
    let mut robot = Robot { name, links, joints, link_index: HashMap::new(), joint_index: HashMap::new(), joint_values: vec![0.0; 0], sensors: Vec::new() };
    robot.joint_values = vec![0.0; robot.joints.len()];
    robot.rebuild_indices();
    Ok(robot)
}

pub fn parse_urdf(xml: &str) -> Result<Robot, String> {
    parse_urdf_with_base(xml, None)
}

pub fn parse_urdf_file(path: &str) -> Result<Robot, String> {
    let xml = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let base = std::path::Path::new(path).parent().map(|p| p.to_string_lossy().to_string());
    parse_urdf_with_base(&xml, base.as_deref())
}

// ---------- forward kinematics ----------
pub fn fk(robot: &Robot) -> HashMap<String, Mat4> {
    let mut out: HashMap<String, Mat4> = HashMap::new();
    let children: HashSet<String> = robot.joints.iter().map(|j| j.child.clone()).collect();
    let mut joints_by_parent: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, j) in robot.joints.iter().enumerate() { joints_by_parent.entry(j.parent.clone()).or_default().push(i); }
    fn visit(robot: &Robot, link_name: &str, parent_tf: Mat4,
             joints_by_parent: &HashMap<String, Vec<usize>>, out: &mut HashMap<String, Mat4>) {
        out.insert(link_name.to_string(), parent_tf);
        if let Some(js) = joints_by_parent.get(link_name) {
            for &ji in js {
                let j = &robot.joints[ji];
                let val = robot.joint_values[ji];
                let rot = match j.joint_type.as_str() {
                    "revolute" | "continuous" => Quat::from_axis_angle(j.axis_vec(), val),
                    _ => Quat::IDENTITY,
                };
                let trans = match j.joint_type.as_str() {
                    "prismatic" => j.axis_vec() * val,
                    _ => Vec3::ZERO,
                };
                let joint_tf = Mat4::from_rotation_translation(j.origin_r_quat() * rot, j.origin_t_vec() + trans);
                visit(robot, &j.child, parent_tf * joint_tf, joints_by_parent, out);
            }
        }
    }
    let roots: Vec<String> = robot.links.iter().map(|l| l.name.clone()).filter(|n| !children.contains(n)).collect();
    for r in roots { visit(robot, &r, Mat4::IDENTITY, &joints_by_parent, &mut out); }
    for l in &robot.links { out.entry(l.name.clone()).or_insert(Mat4::IDENTITY); }
    out
}

// ---------- project ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppearanceConfig {
    pub mode: String,        // "dark" | "light" | "system"
    pub accent: String,      // hex
    pub use_project_override: bool,
}
impl Default for AppearanceConfig {
    fn default() -> Self { Self { mode: "dark".into(), accent: "#3B82F6".into(), use_project_override: false } }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub robot_path: Option<String>,
    pub appearance: AppearanceConfig,
}

impl Project {
    pub fn new(name: &str) -> Self { Self { name: name.into(), robot_path: None, appearance: AppearanceConfig::default() } }
    pub fn save(&self, path: &str) -> Result<(), String> {
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, s).map_err(|e| e.to_string())
    }
    pub fn load(path: &str) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| e.to_string())
    }
}

// ---------- appearance tokens ----------
#[derive(Clone, Debug)]
pub struct ThemeTokens {
    pub bg_primary: [f32;4],
    pub bg_secondary: [f32;4],
    pub surface: [f32;4],
    pub text_primary: [f32;4],
    pub text_secondary: [f32;4],
    pub accent: [f32;4],
    pub border: [f32;4],
}

pub fn tokens_for(mode: &str, accent_hex: &str) -> ThemeTokens {
    let accent = hex_to_rgba(accent_hex);
    let (bg, bg2, surf, tp, ts, border) = if mode == "light" {
        ([0.98,0.98,0.98,1.0],[0.94,0.94,0.94,1.0],[1.0,1.0,1.0,1.0],[0.08,0.08,0.08,1.0],[0.35,0.35,0.35,1.0],[0.8,0.8,0.8,1.0])
    } else {
        ([0.08,0.08,0.09,1.0],[0.12,0.12,0.13,1.0],[0.16,0.16,0.18,1.0],[0.95,0.95,0.95,1.0],[0.6,0.6,0.62,1.0],[0.25,0.25,0.28,1.0])
    };
    ThemeTokens { bg_primary: bg, bg_secondary: bg2, surface: surf, text_primary: tp, text_secondary: ts, accent, border }
}

fn hex_to_rgba(hex: &str) -> [f32;4] {
    let h = hex.trim_start_matches('#');
    if h.len() >= 6 {
        let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(60) as f32 / 255.0;
        let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(130) as f32 / 255.0;
        let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(246) as f32 / 255.0;
        [r, g, b, 1.0]
    } else { [0.23, 0.51, 0.96, 1.0] }
}

// ---------- world ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldObject { pub id: String, pub kind: String, pub position: [f32;3],
    #[serde(default)] pub velocity: [f32;3] }

/// A single imported robot placement in the world. Multiple instances can
/// reference the same URDF but sit at different world offsets so they do not
/// overlap, which is the basis for scene building with several imported models.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RobotInstance {
    pub name: String,
    pub robot: Robot,
    #[serde(default)] pub position: [f32; 3],
    #[serde(default)] pub controller_path: Option<String>,
    #[serde(default = "default_controller_lang")] pub controller_lang: String,
    #[serde(default)] pub controller_code: String,
}

fn default_controller_lang() -> String { "cpp".into() }

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct World { pub robot_instances: Vec<RobotInstance>, pub objects: Vec<WorldObject>, #[serde(default)] pub time: f32,
    #[serde(default)] pub active_instance_index: usize }

impl World {
    pub fn new() -> Self { Self::default() }

    /// Append a robot as a new instance at the origin (used by "Open URDF").
    pub fn add_robot(&mut self, r: Robot) {
        let name = if self.robot_instances.iter().any(|i| i.name == r.name) {
            format!("{} ({})", r.name, self.robot_instances.len() + 1)
        } else { r.name.clone() };
        self.robot_instances.push(RobotInstance { name, robot: r, position: [0.0, 0.0, 0.0], controller_path: None, controller_lang: "cpp".into(), controller_code: String::new() });
    }

    /// Import a robot as a new instance without clearing existing ones, offset
    /// slightly along X so multiple imports do not start on top of each other.
    pub fn import_robot(&mut self, mut r: Robot) {
        let offset = (self.robot_instances.len() as f32) * 0.6;
        r.name = if self.robot_instances.iter().any(|i| i.name == r.name) {
            format!("{} ({})", r.name, self.robot_instances.len() + 1)
        } else { r.name.clone() };
        self.robot_instances.push(RobotInstance { name: r.name.clone(), robot: r, position: [offset, 0.0, 0.0], controller_path: None, controller_lang: "cpp".into(), controller_code: String::new() });
    }

    pub fn active_robot(&self) -> Option<&Robot> {
        self.robot_instances.get(self.active_instance()).map(|i| &i.robot)
    }
    pub fn active_robot_mut(&mut self) -> Option<&mut Robot> {
        let idx = self.active_instance();
        self.robot_instances.get_mut(idx).map(|i| &mut i.robot)
    }
    pub fn active_instance(&self) -> usize {
        if self.robot_instances.is_empty() { 0 } else { self.active_instance_index.min(self.robot_instances.len() - 1) }
    }
    pub fn instance_position(&self, index: usize) -> [f32; 3] {
        self.robot_instances.get(index).map(|i| i.position).unwrap_or([0.0, 0.0, 0.0])
    }
    pub fn set_instance_position(&mut self, index: usize, pos: [f32; 3]) {
        if let Some(i) = self.robot_instances.get_mut(index) { i.position = pos; }
    }

    pub fn step(&mut self, dt: f32) {
        self.time += dt;
        // integrate free objects under gravity (simple)
        for o in &mut self.objects {
            o.velocity[1] += -9.81 * dt;
            for k in 0..3 { o.position[k] += o.velocity[k] * dt; }
            if o.position[1] < 0.0 { o.position[1] = 0.0; o.velocity[1] = 0.0; }
        }
        // encoder sensors: read joint value
        for inst in &mut self.robot_instances {
            for s in &mut inst.robot.sensors {
                if s.kind == "encoder" {
                    // last_value set by caller context; placeholder
                }
            }
        }
    }
    pub fn collides_aabb(&self, a: &[f32;3], b: &[f32;3], ha: f32, hb: f32) -> bool {
        (a[0]-b[0]).abs() < (ha+hb) && (a[1]-b[1]).abs() < (ha+hb) && (a[2]-b[2]).abs() < (ha+hb)
    }
    pub fn validate(&self) -> Vec<String> {
        let mut msgs = Vec::new();
        for inst in &self.robot_instances {
            let r = &inst.robot;
            if r.joints.is_empty() { msgs.push(format!("Robot {} has no joints", r.name)); }
            for j in &r.joints {
                if j.lower >= j.upper { msgs.push(format!("Joint {} has invalid limits", j.name)); }
                if j.joint_type != "fixed" && j.joint_type != "revolute" && j.joint_type != "prismatic" && j.joint_type != "continuous" {
                    msgs.push(format!("Joint {} has unknown type {}", j.name, j.joint_type));
                }
            }
            for l in &r.links {
                if l.visuals.is_empty() { msgs.push(format!("Link {} has no visuals", l.name)); }
            }
        }
        msgs
    }
}


#[cfg(test)]
fn mat_max_abs(a: Mat4, b: Mat4) -> f32 {
    let da = a - b;
    let cols = da.to_cols_array_2d();
    cols.iter().flatten().map(|v| v.abs()).fold(0.0f32, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMPLE_URDF: &str = r#"<?xml version="1.0"?>
<robot name="test_arm">
  <link name="base">
    <visual>
      <geometry><box size="0.2 0.2 0.1"/></geometry>
      <material name="grey"><color rgba="0.6 0.6 0.6 1"/></material>
    </visual>
  </link>
  <link name="link1">
    <visual>
      <origin xyz="0 0 0.25" rpy="0 0 0"/>
      <geometry><cylinder radius="0.05" length="0.5"/></geometry>
      <material name="blue"><color rgba="0.2 0.4 0.8 1"/></material>
    </visual>
  </link>
  <joint name="joint1" type="revolute">
    <parent link="base"/>
    <child link="link1"/>
    <origin xyz="0 0 0.05" rpy="0 0 0"/>
    <axis xyz="0 0 1"/>
    <limit lower="-3.14" upper="3.14"/>
  </joint>
</robot>"#;

    #[test]
    fn test_resolve_mesh_package_uri() {
        let root = std::path::PathBuf::from("/tmp/test_engineer_ros_pkg");
        let urdf_dir = root.join("urdf");
        let meshes_dir = root.join("meshes");
        let _ = std::fs::create_dir_all(&urdf_dir);
        let _ = std::fs::create_dir_all(&meshes_dir);
        let stl_path = meshes_dir.join("link.stl");
        std::fs::write(&stl_path, "solid test\nendsolid test\n").unwrap();

        let urdf_content = r#"<?xml version="1.0"?>
<robot name="ros_bot">
  <link name="base">
    <visual>
      <geometry><mesh filename="package://test_engineer_ros_pkg/meshes/link.stl"/></geometry>
    </visual>
  </link>
</robot>"#;
        let urdf_path = urdf_dir.join("robot.urdf");
        std::fs::write(&urdf_path, urdf_content).unwrap();

        let robot = parse_urdf_file(urdf_path.to_str().unwrap()).expect("parse urdf");
        match &robot.links[0].visuals[0].geom {
            Geom::Mesh { filename, .. } => {
                assert_eq!(
                    filename,
                    stl_path.to_str().unwrap(),
                    "package:// URI must resolve to package root meshes directory!"
                );
            }
            _ => panic!("expected mesh geom"),
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn test_resolve_mesh_path_relative_to_urdf_dir() {
        let dir = std::path::PathBuf::from("/tmp/test_engineer_urdf_pkg");
        let _ = std::fs::create_dir_all(dir.join("meshes"));
        let stl_path = dir.join("meshes").join("part.stl");
        std::fs::write(&stl_path, "solid test\nendsolid test\n").unwrap();

        let urdf_content = r#"<?xml version="1.0"?>
<robot name="mesh_bot">
  <link name="base">
    <visual>
      <geometry><mesh filename="meshes/part.stl" scale="0.001 0.001 0.001"/></geometry>
    </visual>
  </link>
</robot>"#;
        let urdf_path = dir.join("robot.urdf");
        std::fs::write(&urdf_path, urdf_content).unwrap();

        let robot = parse_urdf_file(urdf_path.to_str().unwrap()).expect("parse urdf");
        let link = &robot.links[0];
        match &link.visuals[0].geom {
            Geom::Mesh { filename, scale } => {
                assert_eq!(
                    filename,
                    stl_path.to_str().unwrap(),
                    "Mesh path must resolve relative to URDF directory, not its grandparent!"
                );
                assert_eq!(*scale, [0.001, 0.001, 0.001]);
            }
            _ => panic!("expected mesh geom"),
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_parse_urdf_robot() {
        let r = parse_urdf(SIMPLE_URDF).expect("parse should succeed");
        assert_eq!(r.name, "test_arm");
        assert_eq!(r.links.len(), 2);
        assert_eq!(r.joints.len(), 1);
        assert_eq!(r.joints[0].joint_type, "revolute");
        assert_eq!(r.link_index.len(), 2);
        assert_eq!(r.joint_index.len(), 1);
        assert!(r.link_index.contains_key("base"));
        assert!(r.link_index.contains_key("link1"));
    }

    #[test]
    fn test_parse_urdf_visual_geometry() {
        let r = parse_urdf(SIMPLE_URDF).expect("parse should succeed");
        let base = r.link_index.get("base").unwrap();
        let link = &r.links[*base];
        assert_eq!(link.visuals.len(), 1);
        match &link.visuals[0].geom {
            Geom::Box { size } => {
                assert!((size[0] - 0.2).abs() < 1e-4);
                assert!((size[1] - 0.2).abs() < 1e-4);
                assert!((size[2] - 0.1).abs() < 1e-4);
            }
            _ => panic!("expected box geometry"),
        }
        assert!((link.visuals[0].color[0] - 0.6).abs() < 1e-4);
    }

    #[test]
    fn test_parse_urdf_joint_limits() {
        let r = parse_urdf(SIMPLE_URDF).expect("parse should succeed");
        let j = &r.joints[0];
        assert_eq!(j.parent, "base");
        assert_eq!(j.child, "link1");
        assert!((j.axis[0] - 0.0).abs() < 1e-4);
        assert!((j.axis[1] - 0.0).abs() < 1e-4);
        assert!((j.axis[2] - 1.0).abs() < 1e-4);
        assert!((j.lower - -3.14).abs() < 1e-4);
        assert!((j.upper - 3.14).abs() < 1e-4);
    }

    #[test]
    fn test_fk_base_is_identity() {
        let mut r = parse_urdf(SIMPLE_URDF).expect("parse should succeed");
        r.rebuild_indices();
        let tf = fk(&r);
        let base_tf = tf.get("base").copied().unwrap_or(Mat4::IDENTITY);
        assert!(mat_max_abs(base_tf, Mat4::IDENTITY) < 1e-4);
    }

    #[test]
    fn test_fk_revolute_joint_rotates_child() {
        let mut r = parse_urdf(SIMPLE_URDF).expect("parse should succeed");
        r.rebuild_indices();
        // Zero angle
        let tf0 = fk(&r);
        let l1_zero = tf0.get("link1").copied().unwrap_or(Mat4::IDENTITY);
        // Rotate 90 degrees about Z
        r.joint_values[0] = std::f32::consts::PI / 2.0;
        let tf90 = fk(&r);
        let l1_90 = tf90.get("link1").copied().unwrap_or(Mat4::IDENTITY);
        // link1 origin is at z=0.05 + cylinder extends to z=0.25 from origin
        // With 90 deg rotation about Z, the x/y positions swap sign pattern
        assert!(mat_max_abs(l1_zero, l1_90) > 1e-3, "FK should change with joint angle");
    }

    #[test]
    fn test_fk_angle_back_to_zero() {
        let mut r = parse_urdf(SIMPLE_URDF).expect("parse should succeed");
        r.rebuild_indices();
        let tf0 = fk(&r);
        r.joint_values[0] = std::f32::consts::PI;
        let _ = fk(&r);
        r.joint_values[0] = 0.0;
        let tf_back = fk(&r);
        assert!(mat_max_abs(
            tf0.get("link1").copied().unwrap_or(Mat4::IDENTITY),
            tf_back.get("link1").copied().unwrap_or(Mat4::IDENTITY)) < 1e-4);
    }

    #[test]
    fn test_validate_empty_robot() {
        let mut world = World::default();
        let r = Robot {
            name: "empty".into(),
            links: Vec::new(),
            joints: Vec::new(),
            link_index: HashMap::new(),
            joint_index: HashMap::new(),
            joint_values: Vec::new(),
            sensors: Vec::new(),
        };
        world.add_robot(r);
        let msgs = world.validate();
        assert!(!msgs.is_empty());
        assert!(msgs.iter().any(|m| m.contains("no joints")));
    }

    #[test]
    fn test_project_save_load_roundtrip() {
        let mut p = Project::new("roundtrip");
        p.appearance.accent = "#FF0000".into();
        p.appearance.mode = "light".into();
        p.robot_path = Some("robots/arm.urdf".into());
        let path = "/tmp/engineer_test_project.eng";
        p.save(path).expect("save should succeed");
        let p2 = Project::load(path).expect("load should succeed");
        assert_eq!(p2.name, "roundtrip");
        assert_eq!(p2.appearance.accent, "#FF0000");
        assert_eq!(p2.appearance.mode, "light");
        assert_eq!(p2.robot_path, Some("robots/arm.urdf".into()));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn test_tokens_dark_light_differ() {
        let dark = tokens_for("dark", "#3B82F6");
        let light = tokens_for("light", "#3B82F6");
        assert_ne!(dark.bg_primary, light.bg_primary);
        assert_ne!(dark.text_primary, light.text_primary);
    }

    #[test]
    fn test_collides_aabb() {
        let world = World::default();
        assert!(world.collides_aabb(&[0.0,0.0,0.0], &[0.1,0.0,0.0], 1.0, 1.0));
        assert!(!world.collides_aabb(&[0.0,0.0,0.0], &[10.0,0.0,0.0], 1.0, 1.0));
    }
}
