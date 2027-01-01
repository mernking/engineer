//! MuJoCo backend for Engineer (M23): implements the core
//! [`PhysicsSolver`] trait over `mujoco-rs` (vendored MuJoCo C core —
//! no system install required).
//!
//! Conversion lives in core (`engineer_core::mjcf`); this crate only
//! owns the live model/data pair and the universal motor surface
//! mapping:
//! - position mode → position-servo `ctrl` (target angle/distance)
//! - velocity mode → `ctrl` setpoint integrated by the host each step
//!   (`target += velocity * dt`, clamped to joint limits)
//! - torque mode → recorded; applied as generalized force via `qfrc`
//!   when the model has no torque actuator (position servos stay at
//!   the current setpoint so torque doesn't fight the servo)
//! - disabled motors hold their last setpoint and ignore velocity/torque

use std::collections::HashMap;

use engineer_core::physics::{JointCommand, SolverConfig, SolverState};
use engineer_core::robot::{Joint, MotorMode, Robot};
use engineer_core::PhysicsSolver;
use mujoco_rs::prelude::*;

/// Error returned when a robot cannot be turned into a MuJoCo model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MujocoError {
    /// `MjModel::from_xml_string` rejected the generated MJCF.
    ModelRejected(String),
}

impl std::fmt::Display for MujocoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MujocoError::ModelRejected(m) => write!(f, "MuJoCo rejected the generated model: {m}"),
        }
    }
}

impl std::error::Error for MujocoError {}

/// One MuJoCo instance for one robot.
pub struct MujocoSolver {
    robot: Robot,
    config: SolverConfig,
    // MjData borrows the model; keep the model alive here.
    #[allow(dead_code)]
    model: ModelHandle,
    data: MjData<ModelHandle>,
    /// Per-joint actuator names (`"{joint}_servo"` from the MJCF writer).
    servo_names: HashMap<String, String>,
    /// Per-joint current setpoints (host-integrated velocity mode).
    setpoints: HashMap<String, f64>,
    /// Pending per-step commands keyed `"{joint}:vel"`, `"{joint}:torque"`,
    /// `"{joint}:enabled"` (consumed by `step`).
    pending: HashMap<String, f64>,
}

// MjData is generic over the model handle type; mujoco-rs models are
// shared via Arc (Send + Sync, which PhysicsSolver requires).
type ModelHandle = std::sync::Arc<mujoco_rs::prelude::MjModel>;

impl MujocoSolver {
    /// Build a solver for `robot` from the core MJCF converter.
    pub fn new(robot: Robot, config: SolverConfig) -> Result<Self, MujocoError> {
        let xml = engineer_core::mjcf::robot_to_mjcf(&robot, &config);
        let model: ModelHandle = std::sync::Arc::new(
            mujoco_rs::prelude::MjModel::from_xml_string(&xml)
                .map_err(|e| MujocoError::ModelRejected(e.to_string()))?,
        );
        let servo_names: HashMap<String, String> = robot
            .movable_joints()
            .iter()
            .map(|j| (j.name.clone(), format!("{}_servo", j.name)))
            .collect();
        let data = MjData::new(model.clone());
        let mut solver = Self {
            robot,
            config,
            model,
            data,
            servo_names,
            setpoints: HashMap::new(),
            pending: HashMap::new(),
        };
        solver.reset();
        Ok(solver)
    }

    fn joint_qpos(&self, joint_name: &str) -> Option<f64> {
        let info = self.data.joint(joint_name)?;
        let view = info.view(&self.data);
        view.qpos.first().copied()
    }

    fn joint_qvel(&self, joint_name: &str) -> Option<f64> {
        let info = self.data.joint(joint_name)?;
        let view = info.view(&self.data);
        view.qvel.first().copied()
    }

    fn write_servo(&mut self, joint_name: &str, target: f64) {
        let Some(servo_name) = self.servo_names.get(joint_name).cloned() else {
            return;
        };
        if let Some(act) = self.data.actuator(&servo_name) {
            act.view_mut(&mut self.data).ctrl.copy_from_slice(&[target]);
        }
        self.setpoints.insert(joint_name.to_string(), target);
    }
}

impl PhysicsSolver for MujocoSolver {
    fn name(&self) -> &str {
        "mujoco"
    }

    fn robot(&self) -> &Robot {
        &self.robot
    }

    fn config(&self) -> SolverConfig {
        self.config
    }

    fn step(&mut self, dt: f64) {
        // Velocity-mode integration happens host-side: advance each
        // velocity-mode joint's setpoint, clamped to its URDF limits,
        // then let the position servo chase it this step.
        let joints: Vec<Joint> = self.robot.movable_joints().into_iter().cloned().collect();
        for joint in &joints {
            let key = joint.name.clone();
            let mode = joint.motor_mode;
            let enabled = self
                .pending
                .get(&format!("{key}:enabled"))
                .map(|v| *v != 0.0)
                .unwrap_or(true);
            if !enabled {
                continue;
            }
            match mode {
                MotorMode::Velocity => {
                    let vel = self
                        .pending
                        .get(&format!("{key}:vel"))
                        .copied()
                        .unwrap_or(0.0);
                    let cur = self
                        .setpoints
                        .get(&key)
                        .copied()
                        .or_else(|| self.joint_qpos(&key))
                        .unwrap_or(0.0);
                    let next = (cur + vel * dt) as f32;
                    let clamped = joint.clamped(next) as f64;
                    self.write_servo(&key, clamped);
                }
                MotorMode::Torque => {
                    // Hold the current setpoint; torque applies below.
                    if let Some(&sp) = self.setpoints.get(&key) {
                        self.write_servo(&key, sp);
                    } else if let Some(q) = self.joint_qpos(&key) {
                        self.write_servo(&key, q);
                    }
                }
                MotorMode::Position | MotorMode::Disabled => {}
            }
        }
        self.data.step();
        // Apply pending torques as generalized forces for the *next* step
        // (qfrc_applied persists in mj_step until cleared).
        // (Kept simple: torques accumulate into qfrc_applied via view.)
        for joint in &joints {
            let key = joint.name.clone();
            if joint.motor_mode != MotorMode::Torque {
                continue;
            }
            let torque = self
                .pending
                .get(&format!("{key}:torque"))
                .copied()
                .unwrap_or(0.0);
            if torque == 0.0 {
                continue;
            }
            if let Some(info) = self.data.joint(&key) {
                let mut view = info.view_mut(&mut self.data);
                if let Some(slot) = view.qfrc_applied.first_mut() {
                    *slot = torque;
                }
            }
        }
        self.pending.clear();
    }

    fn state(&self) -> SolverState {
        let mut positions = HashMap::new();
        let mut velocities = HashMap::new();
        for joint in self.robot.movable_joints() {
            if let Some(q) = self.joint_qpos(&joint.name) {
                positions.insert(joint.name.clone(), q);
            }
            if let Some(v) = self.joint_qvel(&joint.name) {
                velocities.insert(joint.name.clone(), v);
            }
        }
        SolverState {
            time: self.data.time(),
            positions,
            velocities,
        }
    }

    fn set_joint_command(&mut self, joint: &Joint, cmd: JointCommand) {
        debug_assert_eq!(joint.name, cmd.joint);
        let key = joint.name.clone();
        // Enabled flag rides along as a pseudo-entry (see step()).
        self.pending
            .insert(format!("{key}:enabled"), if cmd.enabled { 1.0 } else { 0.0 });
        match joint.motor_mode {
            MotorMode::Position => {
                let clamped = joint.clamped(cmd.value as f32) as f64;
                self.write_servo(&key, clamped);
            }
            MotorMode::Velocity => {
                self.pending.insert(format!("{key}:vel"), cmd.value);
            }
            MotorMode::Torque => {
                self.pending.insert(format!("{key}:torque"), cmd.value);
            }
            MotorMode::Disabled => {}
        }
    }

    fn reset(&mut self) {
        self.data.reset();
        self.pending.clear();
        self.setpoints.clear();
        // Seed setpoints at the model's initial pose so holds are stable.
        let names: Vec<String> = self.robot.movable_joints().iter().map(|j| j.name.clone()).collect();
        for name in &names {
            if let Some(q) = self.joint_qpos(name) {
                self.write_servo(name, q);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engineer_core::robot::{Inertial, JointKind, JointLimit, Link, Origin, Visual};

    fn arm() -> Robot {
        Robot {
            name: "arm".to_string(),
            links: vec![
                Link {
                    name: "base".to_string(),
                    visuals: vec![Visual {
                        origin: Origin::default(),
                        geom: engineer_core::Geom::Box { size: [0.2, 0.2, 0.2] },
                        color: None,
                    }],
                    collision: None,
                    inertial: Some(Inertial {
                        origin: Origin::default(),
                        mass: 2.0,
                        inertia: [0.01, 0.0, 0.0, 0.01, 0.0, 0.01],
                    }),
                },
                Link {
                    name: "tip".to_string(),
                    visuals: vec![Visual {
                        origin: Origin::default(),
                        geom: engineer_core::Geom::Sphere { radius: 0.05 },
                        color: None,
                    }],
                    collision: None,
                    inertial: Some(Inertial {
                        origin: Origin::default(),
                        mass: 0.5,
                        inertia: [0.01, 0.0, 0.0, 0.01, 0.0, 0.01],
                    }),
                },
            ],
            joints: vec![Joint {
                name: "j1".to_string(),
                kind: JointKind::Revolute,
                parent: "base".to_string(),
                child: "tip".to_string(),
                origin: Origin { xyz: [0.0, 0.0, 0.2], rpy: [0.0, 0.0, 0.0] },
                axis: [0.0, 1.0, 0.0],
                limit: Some(JointLimit { lower: -1.5, upper: 1.5, effort: 50.0, velocity: 2.0 }),
                damping: 0.1,
                friction: 0.0,
                motor_mode: MotorMode::Position,
            }],
        }
    }

    #[test]
    fn position_servo_moves_joint_to_target() {
        let mut solver = MujocoSolver::new(arm(), SolverConfig::default()).expect("builds model");
        let joint = solver.robot().joints[0].clone();
        solver.set_joint_command(
            &joint,
            JointCommand { joint: "j1".to_string(), value: 0.5, enabled: true },
        );
        for _ in 0..2500 {
            solver.step(0.002);
        }
        let q = solver.state().positions.get("j1").copied().unwrap_or(f64::NAN);
        assert!((q - 0.5).abs() < 0.15, "servo should reach ~0.5, got {q}");
    }

    #[test]
    fn limits_hold_at_bounds() {
        let mut solver = MujocoSolver::new(arm(), SolverConfig::default()).expect("builds model");
        let joint = solver.robot().joints[0].clone();
        solver.set_joint_command(
            &joint,
            JointCommand { joint: "j1".to_string(), value: 10.0, enabled: true },
        );
        for _ in 0..250 {
            solver.step(0.002);
        }
        let q = solver.state().positions.get("j1").copied().unwrap_or(f64::NAN);
        assert!(q <= 1.5 + 1e-6, "joint range clamps at upper limit, got {q}");
    }
}
