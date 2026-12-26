//! Universal motor model: every movable joint is a motor.
//!
//! One `MotorState` per joint drives all three modes uniformly
//! (position targets, velocity commands, torque commands) regardless of
//! host — sliders, the C/C++ SDK, the AI agent, or a physics backend.
//! Position-mode integration is exact (setpoint); velocity mode
//! integrates commanded velocity; torque mode only records the command
//! until a dynamics backend (MuJoCo/Chrono) consumes it.

use crate::robot::{Joint, MotorMode};

/// Live state of one joint's motor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotorState {
    pub mode: MotorMode,
    /// Current position (rad or m), always within joint limits.
    pub position: f32,
    /// Commanded velocity (rad/s or m/s) in velocity mode.
    pub velocity: f32,
    /// Commanded torque/effort in torque mode.
    pub torque: f32,
    pub enabled: bool,
}

impl MotorState {
    pub fn new(joint: &Joint) -> Self {
        Self {
            mode: joint.motor_mode,
            position: joint.clamped(0.0),
            velocity: 0.0,
            torque: 0.0,
            enabled: true,
        }
    }

    /// Advance one timestep. Velocity mode integrates (clamped to
    /// limits, and to the joint's velocity cap when configured);
    /// other modes hold position.
    pub fn step(&mut self, joint: &Joint, dt: f32) {
        if !self.enabled || dt <= 0.0 {
            return;
        }
        if self.mode == MotorMode::Velocity {
            let mut v = self.velocity;
            if let Some(limit) = &joint.limit {
                if limit.velocity > 0.0 {
                    v = v.clamp(-limit.velocity, limit.velocity);
                }
            }
            self.position = joint.clamped(self.position + v * dt);
        }
    }

    /// Set a position target (position mode). Returns the clamped value.
    pub fn set_position(&mut self, joint: &Joint, value: f32) -> f32 {
        self.position = joint.clamped(value);
        self.position
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::robot::{JointKind, JointLimit, Origin};

    fn joint(kind: JointKind) -> Joint {
        Joint {
            name: "j".into(),
            kind,
            parent: "a".into(),
            child: "b".into(),
            origin: Origin::default(),
            axis: [0.0, 0.0, 1.0],
            limit: Some(JointLimit { lower: -1.0, upper: 1.0, effort: 5.0, velocity: 0.5 }),
            damping: 0.0,
            friction: 0.0,
            motor_mode: MotorMode::Position,
        }
    }

    #[test]
    fn velocity_mode_integrates_and_clamps_to_limits() {
        let j = joint(JointKind::Revolute);
        let mut m = MotorState::new(&j);
        m.mode = MotorMode::Velocity;
        m.velocity = 10.0; // clamped to the 0.5 velocity cap
        m.step(&j, 1.0);
        assert_eq!(m.position, 0.5);
        m.step(&j, 10.0);
        assert_eq!(m.position, 1.0, "clamped at upper limit");
    }

    #[test]
    fn disabled_motor_holds_position() {
        let j = joint(JointKind::Continuous);
        let mut m = MotorState::new(&j);
        m.mode = MotorMode::Velocity;
        m.velocity = 1.0;
        m.enabled = false;
        m.step(&j, 1.0);
        assert_eq!(m.position, 0.0);
    }

    #[test]
    fn position_mode_setpoint_clamps() {
        let j = joint(JointKind::Prismatic);
        let mut m = MotorState::new(&j);
        assert_eq!(m.set_position(&j, 5.0), 1.0);
        assert_eq!(m.set_position(&j, 0.25), 0.25);
    }

    #[test]
    fn torque_mode_holds_position_without_dynamics() {
        let j = joint(JointKind::Revolute);
        let mut m = MotorState::new(&j);
        m.mode = MotorMode::Torque;
        m.torque = 3.0;
        m.step(&j, 1.0);
        assert_eq!(m.position, 0.0);
        assert_eq!(m.torque, 3.0);
    }
}
