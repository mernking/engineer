//! Engineer Rust robot-programming SDK (single-file module, std only).
//!
//! Programs run as isolated child processes. stdin/stdout carry the
//! JSON-lines protocol with the Engineer host, so print normal output
//! ONLY through `log()` -- `println!` would corrupt the protocol
//! channel (use `eprintln!` for debugging).
//!
//! The Programs panel links this file as an `rlib` automatically; by hand:
//!
//! ```rust
//! use engineer::Simulation;
//! fn main() {
//!     let mut sim = Simulation::new();
//!     sim.set_joint("sample_arm", "shoulder_yaw", 0.5);
//!     sim.set_motor_mode("sample_arm", "elbow_pitch", "velocity");
//!     sim.set_velocity("sample_arm", "elbow_pitch", 0.25);
//!     sim.log("moving");
//! }
//! ```
//!
//! Every movable joint is a motor (position / velocity / torque modes);
//! fixed joints report an error. All setters return false and set
//! `last_error()` on failure (unknown robot/joint, mode mismatch,
//! disabled motor, transport error).

use std::io::{BufRead, BufReader, Stdin, Stdout, Write};

/// Live state of one joint's motor.
#[derive(Clone, Debug, Default)]
pub struct MotorState {
    /// "disabled" | "position" | "velocity" | "torque"
    pub mode: String,
    pub position: f64,
    pub velocity: f64,
    pub torque: f64,
    pub enabled: bool,
}

/// Client for the Engineer host protocol (child-process side).
pub struct Simulation {
    stdin: BufReader<Stdin>,
    stdout: Stdout,
    last_error: String,
}

impl Simulation {
    pub fn new() -> Self {
        Self {
            stdin: BufReader::new(std::io::stdin()),
            stdout: std::io::stdout(),
            last_error: String::new(),
        }
    }

    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    fn esc(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                other => out.push(other),
            }
        }
        out
    }

    fn send(&mut self, request: &str) -> String {
        if writeln!(self.stdout, "{request}").is_err() || self.stdout.flush().is_err() {
            self.last_error = "transport closed".to_string();
            return String::new();
        }
        let mut line = String::new();
        match self.stdin.read_line(&mut line) {
            Ok(0) | Err(_) => {
                self.last_error = "transport closed".to_string();
                return String::new();
            }
            Ok(_) => {}
        }
        if line.contains("\"ok\":true") {
            line
        } else {
            if let Some(pos) = line.find("\"error\":\"") {
                let rest = &line[pos + "\"error\":\"".len()..];
                let end = rest.find('"').unwrap_or(rest.len());
                self.last_error = rest[..end].to_string();
            } else {
                self.last_error = "no response from Engineer host".to_string();
            }
            line
        }
    }

    fn ok(resp: &str) -> bool {
        resp.contains("\"ok\":true")
    }

    fn number_after(resp: &str, key: &str) -> f64 {
        match resp.find(key) {
            Some(pos) => {
                let rest = &resp[pos + key.len()..];
                // Take the leading numeric run (like C atof): -1.25e-3
                let end = rest
                    .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
                    .unwrap_or(rest.len());
                rest[..end].parse::<f64>().unwrap_or(0.0)
            }
            None => 0.0,
        }
    }

    fn string_after(resp: &str, key: &str) -> String {
        match resp.find(key) {
            Some(pos) => {
                let rest = &resp[pos + key.len()..];
                let end = rest.find('"').unwrap_or(rest.len());
                rest[..end].to_string()
            }
            None => String::new(),
        }
    }

    fn joint_request(&self, cmd: &str, robot: &str, joint: &str, tail: &str) -> String {
        format!(
            "{{\"cmd\":\"{cmd}\",\"robot\":\"{}\",\"joint\":\"{}\"{tail}}}",
            Self::esc(robot),
            Self::esc(joint)
        )
    }

    pub fn set_joint(&mut self, robot: &str, joint: &str, value: f64) -> bool {
        let req = self.joint_request("set_joint", robot, joint, &format!(",\"value\":{value}"));
        Self::ok(&self.send(&req))
    }

    pub fn get_joint(&mut self, robot: &str, joint: &str) -> f64 {
        let req = self.joint_request("get_joint", robot, joint, "");
        let resp = self.send(&req);
        if Self::ok(&resp) { Self::number_after(&resp, "\"value\":") } else { 0.0 }
    }

    pub fn set_motor_mode(&mut self, robot: &str, joint: &str, mode: &str) -> bool {
        let req = self.joint_request(
            "set_motor_mode",
            robot,
            joint,
            &format!(",\"mode\":\"{}\"", Self::esc(mode)),
        );
        Self::ok(&self.send(&req))
    }

    pub fn set_velocity(&mut self, robot: &str, joint: &str, value: f64) -> bool {
        let req =
            self.joint_request("set_velocity", robot, joint, &format!(",\"value\":{value}"));
        Self::ok(&self.send(&req))
    }

    pub fn set_torque(&mut self, robot: &str, joint: &str, value: f64) -> bool {
        let req = self.joint_request("set_torque", robot, joint, &format!(",\"value\":{value}"));
        Self::ok(&self.send(&req))
    }

    pub fn set_motor_enabled(&mut self, robot: &str, joint: &str, enabled: bool) -> bool {
        let req = self.joint_request(
            "set_motor_enabled",
            robot,
            joint,
            &format!(",\"enabled\":{}", if enabled { "true" } else { "false" }),
        );
        Self::ok(&self.send(&req))
    }

    pub fn get_motor(&mut self, robot: &str, joint: &str, out: &mut MotorState) -> bool {
        let req = self.joint_request("get_motor", robot, joint, "");
        let resp = self.send(&req);
        if !Self::ok(&resp) {
            return false;
        }
        out.mode = Self::string_after(&resp, "\"mode\":\"");
        out.position = Self::number_after(&resp, "\"position\":");
        out.velocity = Self::number_after(&resp, "\"velocity\":");
        out.torque = Self::number_after(&resp, "\"torque\":");
        out.enabled = resp.contains("\"enabled\":true");
        true
    }

    pub fn list_joint_names(&mut self, robot: &str) -> Vec<String> {
        let req = format!("{{\"cmd\":\"list_joints\",\"robot\":\"{}\"}}", Self::esc(robot));
        let resp = self.send(&req);
        if !Self::ok(&resp) {
            return Vec::new();
        }
        let mut names = Vec::new();
        let mut rest = resp.as_str();
        while let Some(pos) = rest.find("\"name\":\"") {
            rest = &rest[pos + "\"name\":\"".len()..];
            let end = rest.find('"').unwrap_or(rest.len());
            names.push(rest[..end].to_string());
            rest = &rest[end..];
        }
        names
    }

    pub fn get_time(&mut self) -> f64 {
        let resp = self.send("{\"cmd\":\"get_time\"}");
        if Self::ok(&resp) { Self::number_after(&resp, "\"time\":") } else { 0.0 }
    }

    pub fn log(&mut self, message: &str) {
        let req = format!("{{\"cmd\":\"log\",\"message\":\"{}\"}}", Self::esc(message));
        let _ = self.send(&req);
    }

    /// Pause this program (animation loops: sleep between frames so the
    /// host is not flooded with requests).
    pub fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

impl Default for Simulation {
    fn default() -> Self {
        Self::new()
    }
}
