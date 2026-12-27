"""Engineer Python robot-programming SDK (standard library only).

Programs run as isolated child processes. stdin/stdout carry the
JSON-lines protocol with the Engineer host, so print normal output
ONLY through log() -- raw print() would corrupt the protocol channel
(use file=sys.stderr if you must debug-print).

    from engineer import Simulation

    sim = Simulation()
    sim.set_joint("sample_arm", "shoulder_yaw", 0.5)
    sim.set_motor_mode("sample_arm", "elbow_pitch", "velocity")
    sim.set_velocity("sample_arm", "elbow_pitch", 0.25)
    sim.log("moving")

Every movable joint is a motor (position / velocity / torque modes);
fixed joints report an error. All setters return False and set
last_error on failure (unknown robot/joint, mode mismatch, disabled
motor, transport error).

Run standalone with:  PYTHONPATH=sdk/python python3 your_program.py
(The Programs panel Build copies this module next to your program, so
Build+Run inside Engineer needs no PYTHONPATH.)
"""

import json
import sys
import time


class MotorState:
    """Live state of one joint's motor (mirrors the C++/C/Rust SDKs)."""

    def __init__(self):
        self.mode = ""
        self.position = 0.0
        self.velocity = 0.0
        self.torque = 0.0
        self.enabled = False


class Simulation:
    def __init__(self):
        self.last_error = ""
        self._stdin = sys.stdin
        self._stdout = sys.stdout

    # -- transport ------------------------------------------------------
    def _send(self, request):
        try:
            self._stdout.write(json.dumps(request) + "\n")
            self._stdout.flush()
        except (BrokenPipeError, OSError) as exc:
            self.last_error = f"transport closed: {exc}"
            return {}
        line = self._stdin.readline()
        if not line:
            self.last_error = "transport closed"
            return {}
        try:
            response = json.loads(line)
        except ValueError as exc:
            self.last_error = f"invalid response: {exc}"
            return {}
        if not response.get("ok", False):
            self.last_error = str(response.get("error", "no response from Engineer host"))
            return response
        return response

    def _ok(self, response):
        return bool(response.get("ok", False))

    # -- joints / motors -------------------------------------------------
    def set_joint(self, robot, joint, value):
        return self._ok(self._send(
            {"cmd": "set_joint", "robot": robot, "joint": joint, "value": float(value)}))

    def get_joint(self, robot, joint):
        response = self._send({"cmd": "get_joint", "robot": robot, "joint": joint})
        return float(response.get("value", 0.0)) if self._ok(response) else 0.0

    def set_motor_mode(self, robot, joint, mode):
        return self._ok(self._send(
            {"cmd": "set_motor_mode", "robot": robot, "joint": joint, "mode": mode}))

    def set_velocity(self, robot, joint, value):
        return self._ok(self._send(
            {"cmd": "set_velocity", "robot": robot, "joint": joint, "value": float(value)}))

    def set_torque(self, robot, joint, value):
        return self._ok(self._send(
            {"cmd": "set_torque", "robot": robot, "joint": joint, "value": float(value)}))

    def set_motor_enabled(self, robot, joint, enabled):
        return self._ok(self._send(
            {"cmd": "set_motor_enabled", "robot": robot, "joint": joint,
             "enabled": bool(enabled)}))

    def get_motor(self, robot, joint, out=None):
        """Return a MotorState, or fill `out` (C-style) and return bool-ish.

        Python style: `state = sim.get_motor(robot, joint)` (None on error).
        If `out` is given, it is filled and a bool is returned, matching
        the C/C++/Rust signatures.
        """
        response = self._send({"cmd": "get_motor", "robot": robot, "joint": joint})
        if not self._ok(response):
            return False if out is not None else None
        state = out if out is not None else MotorState()
        state.mode = str(response.get("mode", ""))
        state.position = float(response.get("position", 0.0))
        state.velocity = float(response.get("velocity", 0.0))
        state.torque = float(response.get("torque", 0.0))
        state.enabled = bool(response.get("enabled", False))
        return True if out is not None else state

    def list_joint_names(self, robot):
        response = self._send({"cmd": "list_joints", "robot": robot})
        if not self._ok(response):
            return []
        return [str(j.get("name", "")) for j in response.get("joints", [])]

    def get_time(self):
        response = self._send({"cmd": "get_time"})
        return float(response.get("time", 0.0)) if self._ok(response) else 0.0

    def log(self, message):
        self._send({"cmd": "log", "message": str(message)})

    def sleep_ms(self, ms):
        """Pause this program (animation loops: sleep between frames)."""
        if ms and ms > 0:
            time.sleep(ms / 1000.0)
