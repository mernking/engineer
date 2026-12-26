//! Inverse kinematics: position-only, damped least squares on a numeric
//! Jacobian.
//!
//! Orientation is intentionally out of scope for M17: the solver moves the
//! end link's origin to the target point and leaves orientation to the
//! joint sliders / timeline. Newton-style iteration with a damped
//! pseudo-inverse handles singular poses without blowing up, at the cost
//! of slow convergence near them — acceptable for interactive posing.

use std::collections::HashMap;

use glam::{Mat3, Vec3};

use crate::fk;
use crate::robot::{Joint, Robot};

#[derive(Clone, Debug)]
pub struct IkConfig {
    pub max_iterations: usize,
    /// Stop when the end link is within this many metres of the target.
    pub tolerance: f32,
    /// Damping lambda for the pseudo-inverse (unitless).
    pub damping: f32,
    /// Maximum change per joint per iteration (radians or metres).
    pub step_limit: f32,
}

impl Default for IkConfig {
    fn default() -> Self {
        Self {
            max_iterations: 200,
            tolerance: 1e-4,
            damping: 0.05,
            step_limit: 0.35,
        }
    }
}

#[derive(Clone, Debug)]
pub struct IkResult {
    /// Full joint-value map (unchanged joints keep their input values).
    pub values: HashMap<String, f32>,
    /// Euclidean distance from end link to target after solving, in metres.
    pub residual: f32,
    pub iterations: usize,
    pub converged: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IkError {
    UnknownLink(String),
    InvalidModel(String),
}

impl std::fmt::Display for IkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IkError::UnknownLink(name) => write!(f, "unknown link '{name}'"),
            IkError::InvalidModel(m) => write!(f, "invalid robot model: {m}"),
        }
    }
}

impl std::error::Error for IkError {}

/// Movable joints on the path from the root to `target_link`, root first.
fn chain_to<'a>(robot: &'a Robot, target_link: &str) -> Result<Vec<&'a Joint>, IkError> {
    if robot.link(target_link).is_none() {
        return Err(IkError::UnknownLink(target_link.to_string()));
    }
    let mut chain: Vec<&Joint> = Vec::new();
    let mut current = target_link;
    let mut guard = 0usize;
    while let Some(joint) = robot.parent_joint(current) {
        chain.push(joint);
        current = &joint.parent;
        guard += 1;
        if guard > robot.joints.len() + 1 {
            return Err(IkError::InvalidModel("cycle in joint tree".to_string()));
        }
    }
    chain.reverse();
    Ok(chain)
}

fn end_position(
    robot: &Robot,
    values: &HashMap<String, f32>,
    target_link: &str,
) -> Result<Vec3, IkError> {
    let transforms = fk::compute(robot, values)
        .map_err(|e| IkError::InvalidModel(e.to_string()))?;
    transforms
        .get(target_link)
        .map(|m| m.transform_point3(Vec3::ZERO))
        .ok_or_else(|| IkError::UnknownLink(target_link.to_string()))
}

/// Solve for joint values placing `target_link`'s origin at `target`.
///
/// Only joints on the root→target chain move; all other values pass through.
pub fn solve_position(
    robot: &Robot,
    initial_values: &HashMap<String, f32>,
    target_link: &str,
    target: Vec3,
    config: &IkConfig,
) -> Result<IkResult, IkError> {
    let chain: Vec<&Joint> = chain_to(robot, target_link)?
        .into_iter()
        .filter(|j| j.kind.is_movable())
        .collect();

    let mut values: HashMap<String, f32> = initial_values.clone();
    for joint in &chain {
        let v = values.get(joint.name.as_str()).copied().unwrap_or(0.0);
        values.insert(joint.name.clone(), joint.clamped(v));
    }

    if chain.is_empty() {
        let pos = end_position(robot, &values, target_link)?;
        let residual = (target - pos).length();
        return Ok(IkResult {
            values,
            residual,
            iterations: 0,
            converged: residual <= config.tolerance,
        });
    }

    const EPS: f32 = 1e-4;
    let mut iterations = 0usize;

    for iter in 0..config.max_iterations {
        iterations = iter + 1;
        let pos = end_position(robot, &values, target_link)?;
        let error = target - pos;
        if error.length() <= config.tolerance {
            break;
        }

        // Numeric Jacobian columns for the chain joints.
        let mut columns: Vec<Vec3> = Vec::with_capacity(chain.len());
        for joint in &chain {
            let base = values[joint.name.as_str()];
            // Respect limits: perturb inward if the outward step is blocked.
            let up = joint.clamped(base + EPS);
            let (probe, delta) = if (up - base).abs() > 1e-9 {
                (up, up - base)
            } else {
                let down = joint.clamped(base - EPS);
                (down, down - base)
            };
            if delta.abs() < 1e-12 {
                columns.push(Vec3::ZERO);
                continue;
            }
            let mut probe_values = values.clone();
            probe_values.insert(joint.name.clone(), probe);
            let probe_pos = end_position(robot, &probe_values, target_link)?;
            columns.push((probe_pos - pos) / delta);
        }

        // Damped least squares: dq = J^T (J J^T + lambda^2 I)^-1 error.
        let mut jjt = Mat3::ZERO;
        for col in &columns {
            jjt += Mat3::from_cols(col.x * *col, col.y * *col, col.z * *col);
        }
        let lambda2 = config.damping * config.damping;
        jjt.x_axis.x += lambda2;
        jjt.y_axis.y += lambda2;
        jjt.z_axis.z += lambda2;
        let Some(inv) = jjt.try_inverse() else {
            break;
        };
        let y = inv * error;

        for (joint, col) in chain.iter().zip(columns.iter()) {
            let dq = col.dot(y).clamp(-config.step_limit, config.step_limit);
            let current = values[joint.name.as_str()];
            values.insert(joint.name.clone(), joint.clamped(current + dq));
        }
    }

    // Final residual with the settled values.
    let pos = end_position(robot, &values, target_link)?;
    let residual = (target - pos).length();

    Ok(IkResult {
        values,
        residual,
        iterations,
        converged: residual <= config.tolerance,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robot::{Geom, JointKind, Link, Origin, Visual};

    fn link(name: &str) -> Link {
        Link {
            name: name.to_string(),
            visuals: vec![Visual::new(Geom::Sphere { radius: 0.05 })],
            collision: None,
            inertial: None,
        }
    }

    fn planar_arm() -> Robot {
        Robot {
            name: "arm".into(),
            links: vec![link("base"), link("upper"), link("fore")],
            joints: vec![
                Joint {
                    name: "shoulder".into(),
                    kind: JointKind::Revolute,
                    motor_mode: crate::robot::MotorMode::Position,
                    parent: "base".into(),
                    child: "upper".into(),
                    origin: Origin::default(),
                    axis: [0.0, 0.0, 1.0],
                    limit: None,
                    damping: 0.0,
                    friction: 0.0,
                },
                Joint {
                    name: "elbow".into(),
                    kind: JointKind::Revolute,
                    motor_mode: crate::robot::MotorMode::Position,
                    parent: "upper".into(),
                    child: "fore".into(),
                    origin: Origin::new([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
                    axis: [0.0, 0.0, 1.0],
                    limit: None,
                    damping: 0.0,
                    friction: 0.0,
                },
            ],
        }
    }

    #[test]
    fn solves_a_quarter_turn() {
        let robot = planar_arm();
        let result = solve_position(
            &robot,
            &HashMap::new(),
            "fore",
            Vec3::new(0.0, 1.0, 0.0),
            &IkConfig::default(),
        )
        .unwrap();
        assert!(result.converged, "residual {}", result.residual);
        assert!(result.residual < 1e-3);
        // Shoulder alone can do it; elbow should stay near zero or compensate.
        let pos = end_position(&robot, &result.values, "fore").unwrap();
        assert!((pos - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-3, "pos {pos}");
    }

    #[test]
    fn respects_joint_limits() {
        let mut robot = planar_arm();
        robot.joints[0].limit = Some(crate::robot::JointLimit {
            lower: 0.0,
            upper: 0.2,
            effort: 0.0,
            velocity: 0.0,
        });
        robot.joints[1].limit = Some(crate::robot::JointLimit {
            lower: -0.2,
            upper: 0.2,
            effort: 0.0,
            velocity: 0.0,
        });
        let result = solve_position(
            &robot,
            &HashMap::new(),
            "fore",
            Vec3::new(0.0, 1.0, 0.0),
            &IkConfig::default(),
        )
        .unwrap();
        for joint in robot.movable_joints() {
            let v = result.values[joint.name.as_str()];
            assert_eq!(v, joint.clamped(v), "{} within limits", joint.name);
        }
        assert!(!result.converged, "target needs 90° but limits only allow ~23°");
    }

    #[test]
    fn unreachable_targets_report_non_convergence_not_panic() {
        let robot = planar_arm();
        let result = solve_position(
            &robot,
            &HashMap::new(),
            "fore",
            Vec3::new(10.0, 0.0, 0.0),
            &IkConfig::default(),
        )
        .unwrap();
        assert!(!result.converged);
        assert!(result.residual > 1.0);
        assert!(result.values.values().all(|v| v.is_finite()));
    }

    #[test]
    fn unknown_link_is_an_error() {
        let robot = planar_arm();
        assert!(matches!(
            solve_position(&robot, &HashMap::new(), "nope", Vec3::ZERO, &IkConfig::default()),
            Err(IkError::UnknownLink(_))
        ));
    }

    #[test]
    fn solves_on_the_six_axis_sample_arm() {
        let xml = include_str!("../../../examples/robots/sample_6dof_arm.urdf");
        let report = crate::urdf::import_str(xml, std::path::Path::new("examples/robots")).unwrap();
        let robot = &report.robot;
        assert_eq!(robot.movable_joints().len(), 6);
        assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);

        let start = end_position(robot, &HashMap::new(), "tool_link").unwrap();
        let target = start + Vec3::new(0.35, -0.15, -0.25);
        let result = solve_position(
            robot,
            &HashMap::new(),
            "tool_link",
            target,
            &IkConfig::default(),
        )
        .unwrap();
        assert!(
            result.converged,
            "residual {} after {} iterations (start {start}, target {target})",
            result.residual,
            result.iterations
        );
        let pos = end_position(robot, &result.values, "tool_link").unwrap();
        assert!((pos - target).length() < 2e-3, "pos {pos} vs target {target}");
    }
}
