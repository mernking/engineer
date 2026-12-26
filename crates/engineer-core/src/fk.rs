//! Forward kinematics: joint values → link world transforms.
//!
//! Pure function of the robot model. Missing joint values default to zero
//! (after limit clamping). The transform chain is
//! `parent_link * joint_origin * joint_motion`.

use std::collections::{HashMap, HashSet, VecDeque};

use glam::{Mat4, Quat, Vec3};

use crate::robot::{Joint, Robot};

#[derive(Debug, Clone, PartialEq)]
pub enum FkError {
    /// The kinematic tree is not usable (cycle, unknown link, …).
    InvalidModel(String),
}

impl std::fmt::Display for FkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FkError::InvalidModel(m) => write!(f, "invalid robot model: {m}"),
        }
    }
}

impl std::error::Error for FkError {}

/// Motion of one joint applied in its joint frame.
fn motion_mat4(joint: &Joint, value: f32) -> Mat4 {
    let value = joint.clamped(value);
    match joint.kind {
        crate::robot::JointKind::Fixed => Mat4::IDENTITY,
        crate::robot::JointKind::Revolute | crate::robot::JointKind::Continuous => {
            Mat4::from_quat(Quat::from_axis_angle(joint.axis_unit(), value))
        }
        crate::robot::JointKind::Prismatic => {
            Mat4::from_translation(joint.axis_unit() * value)
        }
    }
}

/// Compute the world transform of every link.
///
/// Returns `Err` only when the tree itself is broken; callers should surface
/// the message instead of guessing.
pub fn compute(
    robot: &Robot,
    joint_values: &HashMap<String, f32>,
) -> Result<HashMap<String, Mat4>, FkError> {
    let problems = robot.validate();
    // Multiple roots are tolerated (each is its own tree), cycles are not.
    let fatal: Vec<&String> = problems
        .iter()
        .filter(|p| !p.contains("root links"))
        .collect();
    if !fatal.is_empty() {
        return Err(FkError::InvalidModel(fatal[0].clone()));
    }

    // parent link -> its outgoing joints
    let mut children: HashMap<&str, Vec<&Joint>> = HashMap::new();
    for joint in &robot.joints {
        children.entry(joint.parent.as_str()).or_default().push(joint);
    }

    let mut transforms: HashMap<String, Mat4> = HashMap::new();
    let mut queue: VecDeque<(String, Mat4)> = VecDeque::new();
    for root in robot.root_links() {
        transforms.insert(root.name.clone(), Mat4::IDENTITY);
        queue.push_back((root.name.clone(), Mat4::IDENTITY));
    }
    if queue.is_empty() && !robot.links.is_empty() {
        return Err(FkError::InvalidModel(format!(
            "robot '{}' has no root link",
            robot.name
        )));
    }

    let mut visited: HashSet<String> = HashSet::new();
    while let Some((link_name, parent_world)) = queue.pop_front() {
        if !visited.insert(link_name.clone()) {
            continue;
        }
        if let Some(outgoing) = children.get(link_name.as_str()) {
            for joint in outgoing {
                let value = joint_values.get(joint.name.as_str()).copied().unwrap_or(0.0);
                let world = parent_world * joint.origin.to_mat4() * motion_mat4(joint, value);
                transforms.insert(joint.child.clone(), world);
                queue.push_back((joint.child.clone(), world));
            }
        }
    }

    if transforms.len() != robot.links.len() {
        let missing: Vec<&str> = robot
            .links
            .iter()
            .map(|l| l.name.as_str())
            .filter(|name| !transforms.contains_key(*name))
            .collect();
        return Err(FkError::InvalidModel(format!(
            "robot '{}' has unreachable links: {}",
            robot.name,
            missing.join(", ")
        )));
    }

    Ok(transforms)
}

/// World-space bounding sphere (centre, radius) of a robot under FK.
/// Used for camera fit and for approximate picking.
pub fn bounding_sphere(
    robot: &Robot,
    transforms: &HashMap<String, Mat4>,
) -> Option<(Vec3, f32)> {
    let mut centre = Vec3::ZERO;
    let mut count = 0usize;
    let mut points: Vec<Vec3> = Vec::new();
    for link in &robot.links {
        if let Some(world) = transforms.get(&link.name) {
            let c = world.transform_point3(Vec3::ZERO);
            points.push(c);
            centre += c;
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    centre /= count as f32;
    let mut radius = 0.0f32;
    for (link, point) in robot.links.iter().zip(points.iter()) {
        // Visual origins offset the geometry from the link frame; include
        // that offset in the fit so the whole model is framed, not just origins.
        let mut reach = (*point - centre).length();
        for visual in link.draw_visuals() {
            let offset = visual.origin.xyz;
            reach = reach.max((*point + Vec3::from_array(offset) - centre).length());
            reach += visual.geom.bounding_radius().unwrap_or(0.5);
        }
        radius = radius.max(reach);
    }
    Some((centre, radius.max(0.05)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robot::{Geom, Joint, JointKind, JointLimit, Link, Origin, Visual};

    fn link(name: &str) -> Link {
        Link {
            name: name.to_string(),
            visuals: vec![Visual::new(Geom::Box { size: [0.1, 0.1, 0.1] })],
            collision: None,
            inertial: None,
        }
    }

    fn joint(name: &str, kind: JointKind, parent: &str, child: &str, origin: Origin, axis: [f32; 3]) -> Joint {
        Joint {
            name: name.to_string(),
            kind,
            motor_mode: crate::robot::MotorMode::Position,
            parent: parent.to_string(),
            child: child.to_string(),
            origin,
            axis,
            limit: None,
            damping: 0.0,
            friction: 0.0,
        }
    }

    /// Two-link planar arm rotating about Z, links extend along +X.
    fn planar_arm() -> Robot {
        Robot {
            name: "arm".into(),
            links: vec![link("base"), link("upper"), link("fore")],
            joints: vec![
                joint("shoulder", JointKind::Revolute, "base", "upper", Origin::default(), [0.0, 0.0, 1.0]),
                joint(
                    "elbow",
                    JointKind::Revolute,
                    "upper",
                    "fore",
                    Origin::new([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
                    [0.0, 0.0, 1.0],
                ),
            ],
        }
    }

    fn pos(transforms: &HashMap<String, Mat4>, name: &str) -> Vec3 {
        transforms[name].transform_point3(Vec3::ZERO)
    }

    #[test]
    fn zero_pose_is_the_urdf_pose() {
        let robot = planar_arm();
        let t = compute(&robot, &HashMap::new()).unwrap();
        assert!((pos(&t, "fore") - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-6);
    }

    #[test]
    fn shoulder_rotation_moves_the_elbow() {
        let robot = planar_arm();
        let mut values = HashMap::new();
        values.insert("shoulder".to_string(), std::f32::consts::FRAC_PI_2);
        let t = compute(&robot, &values).unwrap();
        // Elbow offset (1,0,0) rotated +90° about Z lands on +Y.
        assert!((pos(&t, "fore") - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-5, "{:?}", pos(&t, "fore"));
    }

    #[test]
    fn joint_values_clamp_to_limits() {
        let mut robot = planar_arm();
        robot.joints[0].limit = Some(JointLimit { lower: 0.0, upper: 1.0, effort: 0.0, velocity: 0.0 });
        let mut values = HashMap::new();
        values.insert("shoulder".to_string(), 5.0);
        let t = compute(&robot, &values).unwrap();
        let expected = Vec3::new(1.0f32.cos(), 1.0f32.sin(), 0.0);
        assert!((pos(&t, "fore") - expected).length() < 1e-5);
    }

    #[test]
    fn prismatic_joint_translates_along_its_axis() {
        let robot = Robot {
            name: "lift".into(),
            links: vec![link("base"), link("carriage")],
            joints: vec![joint(
                "slide",
                JointKind::Prismatic,
                "base",
                "carriage",
                Origin::new([0.0, 0.0, 1.0], [0.0, 0.0, 0.0]),
                [1.0, 0.0, 0.0],
            )],
        };
        let mut values = HashMap::new();
        values.insert("slide".to_string(), 0.5);
        let t = compute(&robot, &values).unwrap();
        assert!((pos(&t, "carriage") - Vec3::new(0.5, 0.0, 1.0)).length() < 1e-6);
    }

    #[test]
    fn fixed_joints_pass_the_parent_transform_through() {
        let mut robot = planar_arm();
        robot.links.push(link("tool_mount"));
        robot.joints.push(joint(
            "mount",
            JointKind::Fixed,
            "fore",
            "tool_mount",
            Origin::new([0.0, 0.0, 0.25], [0.0, 0.0, 0.0]),
            [1.0, 0.0, 0.0],
        ));
        let t = compute(&robot, &HashMap::new()).unwrap();
        assert!((pos(&t, "tool_mount") - Vec3::new(1.0, 0.0, 0.25)).length() < 1e-6);
    }

    #[test]
    fn rpy_origin_rotates_child_frames() {
        // Joint origin yawed 90°: even at zero joint value the child link
        // (and anything under it) inherits that yaw.
        let robot = Robot {
            name: "r".into(),
            links: vec![link("base"), link("a"), link("b")],
            joints: vec![
                joint(
                    "yaw",
                    JointKind::Fixed,
                    "base",
                    "a",
                    Origin::new([0.0, 0.0, 0.0], [0.0, 0.0, std::f32::consts::FRAC_PI_2]),
                    [1.0, 0.0, 0.0],
                ),
                joint(
                    "reach",
                    JointKind::Fixed,
                    "a",
                    "b",
                    Origin::new([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
                    [1.0, 0.0, 0.0],
                ),
            ],
        };
        let t = compute(&robot, &HashMap::new()).unwrap();
        assert!((pos(&t, "b") - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-5, "{:?}", pos(&t, "b"));
    }

    #[test]
    fn a_cycle_is_an_error_not_a_hang() {
        let robot = Robot {
            name: "loop".into(),
            links: vec![link("a"), link("b")],
            joints: vec![
                joint("j1", JointKind::Fixed, "a", "b", Origin::default(), [1.0, 0.0, 0.0]),
                joint("j2", JointKind::Fixed, "b", "a", Origin::default(), [1.0, 0.0, 0.0]),
            ],
        };
        assert!(compute(&robot, &HashMap::new()).is_err());
    }

    #[test]
    fn bounding_sphere_covers_the_arm() {
        let robot = planar_arm();
        let t = compute(&robot, &HashMap::new()).unwrap();
        let (centre, radius) = bounding_sphere(&robot, &t).unwrap();
        assert!(radius > 0.5);
        for name in ["base", "upper", "fore"] {
            assert!((pos(&t, name) - centre).length() <= radius + 0.2);
        }
    }
}
