//! Robot model: links, joints, geometry. Renderer-agnostic data only.
//!
//! Coordinates follow URDF convention: Z up, metres, right-handed. Joint
//! values are radians (revolute/continuous) or metres (prismatic), keyed by
//! joint name in [`crate::fk`].

use serde::{Deserialize, Serialize};

/// A rigid transform expressed as URDF origin (translation + fixed-axis RPY).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub xyz: [f32; 3],
    /// Roll, pitch, yaw in radians (fixed-axis X, then Y, then Z).
    pub rpy: [f32; 3],
}

impl Origin {
    pub fn new(xyz: [f32; 3], rpy: [f32; 3]) -> Self {
        Self { xyz, rpy }
    }

    /// Quaternion for fixed-axis RPY: `R = Rz(yaw) * Ry(pitch) * Rx(roll)`.
    pub fn quat(&self) -> glam::Quat {
        let (roll, pitch, yaw) = (self.rpy[0], self.rpy[1], self.rpy[2]);
        glam::Quat::from_axis_angle(glam::Vec3::Z, yaw)
            * glam::Quat::from_axis_angle(glam::Vec3::Y, pitch)
            * glam::Quat::from_axis_angle(glam::Vec3::X, roll)
    }

    pub fn to_mat4(&self) -> glam::Mat4 {
        glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::ONE,
            self.quat(),
            glam::Vec3::from_array(self.xyz),
        )
    }
}

/// Visual/collision geometry of a link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Geom {
    Box { size: [f32; 3] },
    /// Axis along local Z, centred at the origin (URDF convention).
    Cylinder { radius: f32, length: f32 },
    /// Axis along local Z, centred at the origin (URDF convention).
    Capsule { radius: f32, length: f32 },
    Sphere { radius: f32 },
    Mesh { path: String, scale: [f32; 3] },
}

impl Geom {
    /// Radius of a sphere that contains the geometry, for picking/fitting.
    /// Returns `None` for meshes, whose bounds live in the loaded mesh data.
    pub fn bounding_radius(&self) -> Option<f32> {
        match self {
            Geom::Box { size } => {
                let half = glam::Vec3::from_array(*size) * 0.5;
                Some(half.length())
            }
            Geom::Cylinder { radius, length } => {
                Some((*radius).hypot(length * 0.5))
            }
            Geom::Capsule { radius, length } => {
                Some((*radius).hypot(length * 0.5 + radius))
            }
            Geom::Sphere { radius } => Some(*radius),
            Geom::Mesh { .. } => None,
        }
    }

    pub fn is_mesh(&self) -> bool {
        matches!(self, Geom::Mesh { .. })
    }

    /// Human-readable summary for the properties panel.
    pub fn describe(&self) -> String {
        match self {
            Geom::Box { size } => {
                format!("Box {} × {} × {} m", fmt(size[0]), fmt(size[1]), fmt(size[2]))
            }
            Geom::Cylinder { radius, length } => {
                format!("Cylinder r={} m, length {} m", fmt(*radius), fmt(*length))
            }
            Geom::Capsule { radius, length } => {
                format!("Capsule r={} m, length {} m", fmt(*radius), fmt(*length))
            }
            Geom::Sphere { radius } => format!("Sphere r={} m", fmt(*radius)),
            Geom::Mesh { path, scale } => {
                if *scale == [1.0, 1.0, 1.0] {
                    format!("Mesh {path}")
                } else {
                    format!("Mesh {path} (scale {} × {} × {})", fmt(scale[0]), fmt(scale[1]), fmt(scale[2]))
                }
            }
        }
    }
}

fn fmt(v: f32) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i32)
    } else {
        format!("{v:.3}")
    }
}

/// One visual (or collision) occurrence on a link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Visual {
    pub origin: Origin,
    pub geom: Geom,
    /// Material colour as linear-ish sRGB bytes 0..=255 per channel plus
    /// alpha. `None` means "use the theme default".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
}

impl Visual {
    pub fn new(geom: Geom) -> Self {
        Self { origin: Origin::default(), geom, color: None }
    }
}

/// Mass properties.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inertial {
    pub origin: Origin,
    pub mass: f32,
    /// `[ixx, ixy, ixz, iyy, iyz, izz]` in kg·m².
    pub inertia: [f32; 6],
}

/// A rigid body in the kinematic tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub name: String,
    #[serde(default)]
    pub visuals: Vec<Visual>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collision: Option<Visual>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inertial: Option<Inertial>,
}

impl Link {
    /// Geometry to draw: visuals if present, else the collision fallback.
    pub fn draw_visuals(&self) -> Vec<&Visual> {
        if !self.visuals.is_empty() {
            self.visuals.iter().collect()
        } else {
            self.collision.iter().collect()
        }
    }

    pub fn bounding_radius(&self) -> f32 {
        self.draw_visuals()
            .iter()
            .filter_map(|v| v.geom.bounding_radius())
            .fold(0.1f32, f32::max)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JointKind {
    Revolute,
    Continuous,
    Prismatic,
    #[default]
    Fixed,
}

impl JointKind {
    pub fn label(self) -> &'static str {
        match self {
            JointKind::Revolute => "revolute",
            JointKind::Continuous => "continuous",
            JointKind::Prismatic => "prismatic",
            JointKind::Fixed => "fixed",
        }
    }

    pub fn is_movable(self) -> bool {
        !matches!(self, JointKind::Fixed)
    }
}

/// How a joint's motor is driven. Every movable joint is a motor
/// (revolute/continuous = rotary, prismatic = linear) driven through
/// this one uniform surface — sliders, SDK, agent, and physics
/// backends all set modes/commands here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotorMode {
    Disabled,
    #[default]
    Position,
    Velocity,
    Torque,
}

impl MotorMode {
    pub fn label(self) -> &'static str {
        match self {
            MotorMode::Disabled => "disabled",
            MotorMode::Position => "position",
            MotorMode::Velocity => "velocity",
            MotorMode::Torque => "torque",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "disabled" => Some(MotorMode::Disabled),
            "position" => Some(MotorMode::Position),
            "velocity" => Some(MotorMode::Velocity),
            "torque" => Some(MotorMode::Torque),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointLimit {
    pub lower: f32,
    pub upper: f32,
    pub effort: f32,
    pub velocity: f32,
}

/// One joint connecting a parent link to a child link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub kind: JointKind,
    pub parent: String,
    pub child: String,
    #[serde(default)]
    pub origin: Origin,
    /// Rotation/translation axis expressed in the joint frame.
    #[serde(default = "default_axis")]
    pub axis: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<JointLimit>,
    #[serde(default)]
    pub damping: f32,
    #[serde(default)]
    pub friction: f32,
    /// Motor control mode for this joint (position by default).
    #[serde(default)]
    pub motor_mode: MotorMode,
}

fn default_axis() -> [f32; 3] {
    [1.0, 0.0, 0.0]
}

impl Joint {
    /// Every movable joint is a motor; fixed joints are not.
    pub fn is_motor(&self) -> bool {
        self.kind.is_movable()
    }

    /// The axis as a unit vector; falls back to +X for a zero axis.
    pub fn axis_unit(&self) -> glam::Vec3 {
        let axis = glam::Vec3::from_array(self.axis);
        if axis.length_squared() < 1e-12 {
            glam::Vec3::X
        } else {
            axis.normalize()
        }
    }

    /// Clamp a commanded value to this joint's limits.
    pub fn clamped(&self, value: f32) -> f32 {
        match self.kind {
            JointKind::Fixed => 0.0,
            JointKind::Continuous => value,
            JointKind::Revolute | JointKind::Prismatic => match self.limit {
                Some(limit) if limit.lower <= limit.upper => value.clamp(limit.lower, limit.upper),
                _ => value,
            },
        }
    }

    /// Slider range for the UI when no explicit limit exists.
    pub fn slider_range(&self) -> (f32, f32) {
        match self.kind {
            JointKind::Fixed => (0.0, 0.0),
            JointKind::Continuous => (-std::f32::consts::PI, std::f32::consts::PI),
            JointKind::Prismatic => match self.limit {
                Some(l) => (l.lower, l.upper),
                None => (-1.0, 1.0),
            },
            JointKind::Revolute => match self.limit {
                Some(l) => (l.lower, l.upper),
                None => (-std::f32::consts::PI, std::f32::consts::PI),
            },
        }
    }
}

/// A robot: a tree of links connected by joints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Robot {
    pub name: String,
    #[serde(default)]
    pub links: Vec<Link>,
    #[serde(default)]
    pub joints: Vec<Joint>,
    /// Gear pairs / powertrain shafts (M24, Chrono). Empty for plain
    /// articulated robots; solvers that don't model gears ignore them
    /// (kinematic coupling is still enforced by joint limits).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gears: Vec<GearPair>,
}

/// A gear pair coupling two revolute joints with a fixed ratio
/// (`ratio = teeth(driver) / teeth(driven)`, sign included for external
/// mesh). The driver shaft is a motor like any other (principle 6).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GearPair {
    /// Driver joint name.
    pub driver_joint: String,
    /// Driven joint name.
    pub driven_joint: String,
    /// Output/input angular velocity ratio (signed).
    pub ratio: f32,
    /// Optional module (mm) / teeth counts for diagnostics; unused by
    /// the kinematic solver, used by Chrono gear geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teeth_driver: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teeth_driven: Option<u32>,
}

impl Robot {
    pub fn link(&self, name: &str) -> Option<&Link> {
        self.links.iter().find(|l| l.name == name)
    }

    pub fn joint(&self, name: &str) -> Option<&Joint> {
        self.joints.iter().find(|j| j.name == name)
    }

    /// The joint that moves `link` (its parent joint), if any.
    pub fn parent_joint(&self, link: &str) -> Option<&Joint> {
        self.joints.iter().find(|j| j.child == link)
    }

    /// Links that are not any joint's child — tree roots (normally one).
    pub fn root_links(&self) -> Vec<&Link> {
        let children: std::collections::HashSet<&str> =
            self.joints.iter().map(|j| j.child.as_str()).collect();
        self.links.iter().filter(|l| !children.contains(l.name.as_str())).collect()
    }

    /// Movable joints in declaration order.
    pub fn movable_joints(&self) -> Vec<&Joint> {
        self.joints.iter().filter(|j| j.kind.is_movable()).collect()
    }

    /// Structural problems, as human-readable diagnostics.
    /// An empty result means the model is a well-formed single tree.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let link_names: std::collections::HashSet<&str> =
            self.links.iter().map(|l| l.name.as_str()).collect();

        if self.links.len() != link_names.len() {
            problems.push(format!("robot '{}' has duplicate link names", self.name));
        }
        let joint_names: std::collections::HashSet<&str> =
            self.joints.iter().map(|j| j.name.as_str()).collect();
        if self.joints.len() != joint_names.len() {
            problems.push(format!("robot '{}' has duplicate joint names", self.name));
        }

        let mut seen_children: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for joint in &self.joints {
            if !link_names.contains(joint.parent.as_str()) {
                problems.push(format!("joint '{}' references unknown parent link '{}'", joint.name, joint.parent));
            }
            if !link_names.contains(joint.child.as_str()) {
                problems.push(format!("joint '{}' references unknown child link '{}'", joint.name, joint.child));
            }
            if !seen_children.insert(joint.child.as_str()) {
                problems.push(format!("link '{}' is the child of more than one joint", joint.child));
            }
        }

        match self.root_links().len() {
            1 => {}
            0 if !self.links.is_empty() => {
                problems.push(format!("robot '{}' has no root link (cycle?)", self.name));
            }
            n => problems.push(format!(
                "robot '{}' has {n} root links; expected exactly 1",
                self.name
            )),
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_link(name: &str) -> Link {
        Link {
            name: name.to_string(),
            visuals: vec![Visual::new(Geom::Box { size: [1.0, 1.0, 1.0] })],
            collision: None,
            inertial: None,
        }
    }

    fn joint(name: &str, parent: &str, child: &str) -> Joint {
        Joint {
            name: name.to_string(),
            kind: JointKind::Revolute,
            motor_mode: MotorMode::Position,
            parent: parent.to_string(),
            child: child.to_string(),
            origin: Origin::default(),
            axis: [0.0, 0.0, 1.0],
            limit: None,
            damping: 0.0,
            friction: 0.0,
        }
    }

    #[test]
    fn rpy_is_fixed_axis_z_y_x() {
        // Yaw 90° about Z maps +X to +Y.
        let origin = Origin::new([0.0, 0.0, 0.0], [0.0, 0.0, std::f32::consts::FRAC_PI_2]);
        let p = origin.to_mat4().transform_point3(glam::Vec3::X);
        assert!((p - glam::Vec3::Y).length() < 1e-5, "got {p}");
    }

    #[test]
    fn validate_accepts_a_clean_tree() {
        let robot = Robot {
            name: "arm".into(),
            links: vec![box_link("base"), box_link("tip")],
            joints: vec![joint("j1", "base", "tip")],
        };
        assert!(robot.validate().is_empty(), "{:?}", robot.validate());
    }

    #[test]
    fn validate_flags_unknown_links() {
        let robot = Robot {
            name: "arm".into(),
            links: vec![box_link("base")],
            joints: vec![joint("j1", "base", "ghost")],
        };
        let problems = robot.validate();
        assert!(problems.iter().any(|p| p.contains("ghost")), "{problems:?}");
    }

    #[test]
    fn validate_flags_multiple_roots() {
        let robot = Robot {
            name: "arm".into(),
            links: vec![box_link("a"), box_link("b")],
            joints: vec![],
        };
        assert!(robot.validate().iter().any(|p| p.contains("2 root")));
    }

    #[test]
    fn collision_is_the_draw_fallback() {
        let mut link = box_link("l");
        link.visuals.clear();
        link.collision = Some(Visual::new(Geom::Sphere { radius: 0.5 }));
        assert_eq!(link.draw_visuals().len(), 1);
    }

    #[test]
    fn revolute_values_clamp_to_limits() {
        let mut j = joint("j", "a", "b");
        j.limit = Some(JointLimit { lower: -1.0, upper: 1.0, effort: 0.0, velocity: 0.0 });
        assert_eq!(j.clamped(5.0), 1.0);
        assert_eq!(j.clamped(-5.0), -1.0);
        assert_eq!(j.clamped(0.25), 0.25);
    }

    #[test]
    fn continuous_joints_do_not_clamp() {
        let mut j = joint("j", "a", "b");
        j.kind = JointKind::Continuous;
        j.limit = Some(JointLimit { lower: 0.0, upper: 1.0, effort: 0.0, velocity: 0.0 });
        assert_eq!(j.clamped(9.0), 9.0);
    }

    #[test]
    fn bounding_radius_covers_box_corners() {
        let g = Geom::Box { size: [2.0, 2.0, 2.0] };
        assert!((g.bounding_radius().unwrap() - 3f32.sqrt()).abs() < 1e-5);
        assert_eq!(Geom::Sphere { radius: 0.5 }.bounding_radius(), Some(0.5));
        assert_eq!(Geom::Mesh { path: "x.stl".into(), scale: [1.0; 3] }.bounding_radius(), None);
    }
}
