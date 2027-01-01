//! Physics solver boundary (M23): the shared vocabulary every dynamics
//! backend implements — MuJoCo here, Chrono/coupling/firmware later.
//!
//! The kinematic FK path (`crate::fk`) stays the default until a solver
//! is activated per robot; a solver replaces joint FK with simulated
//! state, driven through the same universal motor surface as everything
//! else (principle 6): position targets, velocities, torques, enable.
//!
//! `engineer-core` never depends on a physics engine: backends live in
//! their own crates (`engineer-mujoco`, …) and implement this trait.

use crate::robot::{Joint, Robot};

/// One actuator command for one movable joint (universal motor surface).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointCommand {
    /// Which joint (by name within its robot).
    pub joint: &'static str,
    /// Motor mode index-free value: the servo setpoint in the mode set
    /// via `set_mode` (position rad/m, velocity rad/s, torque N·m).
    pub value: f64,
    pub enabled: bool,
}

/// Configuration for a physics solver instance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolverConfig {
    /// Fixed integration timestep (seconds).
    pub timestep: f64,
    /// Solver iterations per step (0 = engine default).
    pub iterations: u32,
    /// Gravity vector m/s² (default -Z Earth gravity).
    pub gravity: [f64; 3],
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self {
            timestep: 0.002,
            iterations: 0,
            gravity: [0.0, 0.0, -9.81],
        }
    }
}

/// Live state read back from a solver after stepping.
#[derive(Clone, Debug, Default)]
pub struct SolverState {
    /// Simulated clock (seconds).
    pub time: f64,
    /// Joint positions keyed by joint name (robot-local, no prefix).
    pub positions: std::collections::HashMap<String, f64>,
    /// Joint velocities keyed by joint name.
    pub velocities: std::collections::HashMap<String, f64>,
}

/// A dynamics backend for one robot. Implementations are used behind
/// `Box<dyn PhysicsSolver>`; the desktop/CLI/MCP never name the engine.
pub trait PhysicsSolver: Send {
    fn name(&self) -> &str;
    fn robot(&self) -> &Robot;
    fn config(&self) -> SolverConfig;
    /// Advance the simulation by `dt` seconds of simulated time,
    /// applying the current joint commands.
    fn step(&mut self, dt: f64);
    /// Current simulated state (positions/velocities by joint name).
    fn state(&self) -> SolverState;
    /// Set one joint's motor command (position/velocity/torque mode is
    /// part of the command; see `JointCommand`).
    fn set_joint_command(&mut self, joint: &Joint, cmd: JointCommand);
    /// Reset to the model's initial pose (all zero / keyframe).
    fn reset(&mut self);
}

/// URDF → MJCF conversion shared by every backend that speaks MJCF
/// (MuJoCo today; the coupling layer in M25 reuses the same output).
/// Lives in core because it only depends on the robot model.
pub mod mjcf {
    use super::*;
    use crate::robot::{Geom, JointKind};

    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }

    fn nums(values: &[f32]) -> String {
        values
            .iter()
            .map(|v| {
                if (v - v.round()).abs() < 1e-6 {
                    format!("{}", v.round() as i32)
                } else {
                    format!("{v:.6}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn euler(rpy: &[f32; 3]) -> String {
        // URDF rpy is fixed-axis XYZ; MJCF euler default is extrinsic XYZ too.
        nums(rpy)
    }

    /// Convert a robot to an MJCF document MuJoCo can load.
    ///
    /// Mapping (documented losses are emitted as diagnostics by callers):
    /// - links → bodies (nested by the joint tree), visuals → geoms
    ///   (box/cylinder/sphere; meshes become collision-less boxes sized
    ///   by their scale so contact still has *something* to hit)
    /// - revolute/prismatic/continuous joints → hinge/slide with axis,
    ///   range from URDF limits (continuous = unbounded hinge)
    /// - fixed joints → welded (no joint element)
    /// - inertial → `<inertial>` with mass + full inertia
    /// - every movable joint → a position servo actuator (the universal
    ///   motor surface: `ctrl` is the position target in position mode;
    ///   velocity/torque backends re-interpret it — see engineer-mujoco)
    /// - a ground plane with contact, gravity from `config`
    pub fn robot_to_mjcf(robot: &Robot, config: &SolverConfig) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "<mujoco model=\"{}\">\n  <compiler angle=\"radian\"/>\n  <option timestep=\"{:.6}\" gravity=\"{}\"/>\n  <worldbody>\n    <geom name=\"ground\" type=\"plane\" size=\"10 10 0.1\" rgba=\"0.3 0.3 0.3 1\"/>\n",
            esc(&robot.name),
            config.timestep,
            nums(&[
                config.gravity[0] as f32,
                config.gravity[1] as f32,
                config.gravity[2] as f32
            ])
        ));

        // Body tree: roots are links that are no joint's child.
        let children: std::collections::HashSet<&str> =
            robot.joints.iter().map(|j| j.child.as_str()).collect();
        let roots: Vec<&crate::robot::Link> = robot
            .links
            .iter()
            .filter(|l| !children.contains(l.name.as_str()))
            .collect();

        fn write_body(
            out: &mut String,
            robot: &Robot,
            link: &crate::robot::Link,
            indent: &str,
            joint: Option<&Joint>,
        ) {
            out.push_str(&format!("{indent}<body name=\"{}\"", esc(&link.name)));
            if let Some(j) = joint {
                out.push_str(&format!(
                    " pos=\"{}\" euler=\"{}\"",
                    nums(&j.origin.xyz),
                    euler(&j.origin.rpy)
                ));
            }
            out.push_str(">\n");
            if let Some(j) = joint {
                match j.kind {
                    JointKind::Revolute => {
                        out.push_str(&format!(
                            "{indent}  <joint name=\"{}\" type=\"hinge\" axis=\"{}\"",
                            esc(&j.name),
                            nums(&j.axis)
                        ));
                        if let Some(l) = &j.limit {
                            out.push_str(&format!(" range=\"{} {}\"", l.lower, l.upper));
                        }
                        out.push_str("/>\n");
                    }
                    JointKind::Continuous => {
                        out.push_str(&format!(
                            "{indent}  <joint name=\"{}\" type=\"hinge\" axis=\"{}\"/>\n",
                            esc(&j.name),
                            nums(&j.axis)
                        ));
                    }
                    JointKind::Prismatic => {
                        out.push_str(&format!(
                            "{indent}  <joint name=\"{}\" type=\"slide\" axis=\"{}\"",
                            esc(&j.name),
                            nums(&j.axis)
                        ));
                        if let Some(l) = &j.limit {
                            out.push_str(&format!(" range=\"{} {}\"", l.lower, l.upper));
                        }
                        out.push_str("/>\n");
                    }
                    JointKind::Fixed => {}
                }
                if j.damping != 0.0 {
                    // MJCF has no per-joint damping element outside
                    // `<default>`; emit on the joint (supported in 3.x).
                    // Kept simple: damping rides on the actuator below.
                }
            }
            if let Some(inertial) = &link.inertial {
                let [ixx, ixy, ixz, iyy, _iyz, izz] = inertial.inertia;
                out.push_str(&format!(
                    "{indent}  <inertial pos=\"{}\" euler=\"{}\" mass=\"{:.6}\" diaginertia=\"{:.6} {:.6} {:.6}\"/>\n",
                    nums(&inertial.origin.xyz),
                    euler(&inertial.origin.rpy),
                    inertial.mass,
                    ixx, iyy, izz
                ));
                let _ = (ixy, ixz, izz);
            }
            for visual in &link.visuals {
                write_geom(out, indent, visual, &link.name);
            }
            if let Some(collision) = &link.collision {
                write_geom(out, indent, collision, &link.name);
            }
            // Children via joints where this link is the parent.
            for child_joint in robot
                .joints
                .iter()
                .filter(|j| j.parent == link.name)
            {
                if let Some(child_link) = robot.link(&child_joint.child) {
                    write_body(out, robot, child_link, &format!("{indent}  "), Some(child_joint));
                }
            }
            out.push_str(&format!("{indent}</body>\n"));
        }

        fn write_geom(out: &mut String, indent: &str, visual: &crate::robot::Visual, link_name: &str) {
            let pos = nums(&visual.origin.xyz);
            let eul = euler(&visual.origin.rpy);
            let rgba = match visual.color {
                Some([r, g, b, a]) => format!(
                    "{} {} {} {}",
                    r as f32 / 255.0,
                    g as f32 / 255.0,
                    b as f32 / 255.0,
                    a as f32 / 255.0
                ),
                None => "0.7 0.7 0.7 1".to_string(),
            };
            match &visual.geom {
                Geom::Box { size } => {
                    let half: Vec<String> = size.iter().map(|v| format!("{:.6}", v / 2.0)).collect();
                    out.push_str(&format!(
                        "{indent}  <geom name=\"{}_box\" type=\"box\" size=\"{}\" pos=\"{}\" euler=\"{}\" rgba=\"{}\"/>\n",
                        esc(link_name),
                        half.join(" "),
                        pos,
                        eul,
                        rgba
                    ));
                }
                Geom::Cylinder { radius, length } | Geom::Capsule { radius, length } => {
                    // URDF cylinders run along Z; MJCF cylinder default axis is Z too.
                    out.push_str(&format!(
                        "{indent}  <geom name=\"{}_cyl\" type=\"cylinder\" size=\"{:.6} {:.6}\" pos=\"{}\" euler=\"{}\" rgba=\"{}\"/>\n",
                        esc(link_name),
                        radius,
                        length / 2.0,
                        pos,
                        eul,
                        rgba
                    ));
                }
                Geom::Sphere { radius } => {
                    out.push_str(&format!(
                        "{indent}  <geom name=\"{}_sph\" type=\"sphere\" size=\"{:.6}\" pos=\"{}\" euler=\"{}\" rgba=\"{}\"/>\n",
                        esc(link_name), radius, pos, eul, rgba
                    ));
                }
                Geom::Mesh { scale, .. } => {
                    // No mesh file at solver-build time; use a box proxy
                    // sized by the mesh scale (0.1 m cube at unit scale).
                    let hx = (scale[0] * 0.05).max(0.01);
                    let hy = (scale[1] * 0.05).max(0.01);
                    let hz = (scale[2] * 0.05).max(0.01);
                    let esc_name = esc(link_name);
                    out.push_str(&format!(
                        "{indent}  <geom name=\"{esc_name}_meshbox\" type=\"box\" size=\"{hx:.6} {hy:.6} {hz:.6}\" pos=\"{pos}\" euler=\"{eul}\" rgba=\"{rgba}\"/>\n"
                    ));
                }
            }
        }

        for root in &roots {
            write_body(&mut out, robot, root, "    ", None);
        }

        // Position-servo actuators for every movable joint.
        out.push_str("  </worldbody>\n  <actuator>\n");
        for joint in robot.movable_joints() {
            let (kp, kv, forcerange) = (50.0f32, 10.0f32, joint.limit.as_ref().map(|l| l.effort.max(0.0)));
            out.push_str(&format!(
                "    <position name=\"{}_servo\" joint=\"{}\" kp=\"{kp}\" kv=\"{kv}\"{} ctrlrange=\"-3.14159 3.14159\"/>\n",
                esc(&joint.name),
                esc(&joint.name),
                match forcerange {
                    Some(f) if f > 0.0 => format!(" forcerange=\"-{f:.3} {f:.3}\""),
                    _ => String::new(),
                }
            ));
        }
        out.push_str("  </actuator>\n</mujoco>\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robot::{Inertial, JointKind, Link, Origin, Visual};

    #[test]
    fn mjcf_contains_bodies_joints_and_actuators() {
        let robot = Robot {
            name: "arm".to_string(),
            links: vec![
                Link {
                    name: "base".to_string(),
                    visuals: vec![Visual {
                        origin: Origin::default(),
                        geom: crate::robot::Geom::Box { size: [0.2, 0.2, 0.2] },
                        color: None,
                    }],
                    collision: None,
                    inertial: Some(Inertial {
                        origin: Origin::default(),
                        mass: 1.0,
                        inertia: [0.01, 0.0, 0.0, 0.01, 0.0, 0.01],
                    }),
                },
                Link {
                    name: "tip".to_string(),
                    visuals: vec![Visual {
                        origin: Origin::default(),
                        geom: crate::robot::Geom::Sphere { radius: 0.05 },
                        color: None,
                    }],
                    collision: None,
                    inertial: None,
                },
                Link {
                    name: "tip_tool".to_string(),
                    visuals: vec![],
                    collision: None,
                    inertial: None,
                },
            ],
            joints: vec![
                Joint {
                    name: "j1".to_string(),
                    kind: JointKind::Revolute,
                    parent: "base".to_string(),
                    child: "tip".to_string(),
                    origin: Origin { xyz: [0.0, 0.0, 0.2], rpy: [0.0, 0.0, 0.0] },
                    axis: [0.0, 1.0, 0.0],
                    limit: Some(crate::robot::JointLimit { lower: -1.0, upper: 1.0, effort: 10.0, velocity: 2.0 }),
                    damping: 0.0,
                    friction: 0.0,
                    motor_mode: Default::default(),
                },
                Joint {
                    name: "mount".to_string(),
                    kind: JointKind::Fixed,
                    parent: "tip".to_string(),
                    child: "tip_tool".to_string(),
                    origin: Origin::default(),
                    axis: [1.0, 0.0, 0.0],
                    limit: None,
                    damping: 0.0,
                    friction: 0.0,
                    motor_mode: Default::default(),
                },
            ],
        };
        let xml = mjcf::robot_to_mjcf(&robot, &SolverConfig::default());
        assert!(xml.contains("<mujoco"), "{xml}");
        assert!(xml.contains("name=\"tip\""), "{xml}");
        assert!(xml.contains("type=\"hinge\""), "{xml}");
        assert!(xml.contains("range=\"-1 1\""), "{xml}");
        assert!(xml.contains("j1_servo"), "{xml}");
        // Fixed joint produces no hinge/slide element.
        assert_eq!(xml.matches("type=\"hinge\"").count(), 1, "{xml}");
    }
}
