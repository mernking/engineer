// Engineer C++ robot-programming SDK (header-only).
//
// Programs run as isolated child processes. stdin/stdout carry the
// JSON-lines protocol with the Engineer host, so print normal output
// ONLY through log() — raw printf would corrupt the protocol channel.
//
//   #include "engineer.hpp"
//   int main() {
//     engineer::Simulation sim;
//     sim.set_joint("sample_arm", "shoulder_yaw", 0.5);
//     sim.set_motor_mode("sample_arm", "elbow_pitch", "velocity");
//     sim.set_velocity("sample_arm", "elbow_pitch", 0.25);
//     sim.log("moving");
//     return 0;
//   }
//
// Every movable joint is a motor (position / velocity / torque modes);
// fixed joints report an error. All setters return false and set
// last_error() on failure (unknown robot/joint, mode mismatch,
// disabled motor, transport error).

#pragma once

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <thread>
#include <vector>

namespace engineer {

struct MotorState {
    std::string mode;   // "disabled" | "position" | "velocity" | "torque"
    double position = 0.0;
    double velocity = 0.0;
    double torque = 0.0;
    bool enabled = false;
};

class Simulation {
  public:
    Simulation() = default;

    std::string last_error() const { return last_error_; }

    bool set_joint(const std::string& robot, const std::string& joint, double value) {
        std::string req = "{\"cmd\":\"set_joint\",\"robot\":\"" + esc(robot) +
                          "\",\"joint\":\"" + esc(joint) + "\",\"value\":" + num(value) + "}";
        return ok(send(req));
    }

    double get_joint(const std::string& robot, const std::string& joint) {
        std::string req = "{\"cmd\":\"get_joint\",\"robot\":\"" + esc(robot) +
                          "\",\"joint\":\"" + esc(joint) + "\"}";
        std::string resp = send(req);
        if (!ok(resp)) return 0.0;
        return number_after(resp, "\"value\":");
    }

    bool set_motor_mode(const std::string& robot, const std::string& joint,
                        const std::string& mode) {
        std::string req = "{\"cmd\":\"set_motor_mode\",\"robot\":\"" + esc(robot) +
                          "\",\"joint\":\"" + esc(joint) + "\",\"mode\":\"" + esc(mode) + "\"}";
        return ok(send(req));
    }

    bool set_velocity(const std::string& robot, const std::string& joint, double value) {
        return set_motor_value("set_velocity", robot, joint, value);
    }

    bool set_torque(const std::string& robot, const std::string& joint, double value) {
        return set_motor_value("set_torque", robot, joint, value);
    }

    bool set_motor_enabled(const std::string& robot, const std::string& joint, bool enabled) {
        std::string req = "{\"cmd\":\"set_motor_enabled\",\"robot\":\"" + esc(robot) +
                          "\",\"joint\":\"" + esc(joint) +
                          "\",\"enabled\":" + (enabled ? "true" : "false") + "}";
        return ok(send(req));
    }

    bool get_motor(const std::string& robot, const std::string& joint, MotorState& out) {
        std::string req = "{\"cmd\":\"get_motor\",\"robot\":\"" + esc(robot) +
                          "\",\"joint\":\"" + esc(joint) + "\"}";
        std::string resp = send(req);
        if (!ok(resp)) return false;
        out.mode = string_after(resp, "\"mode\":\"");
        out.position = number_after(resp, "\"position\":");
        out.velocity = number_after(resp, "\"velocity\":");
        out.torque = number_after(resp, "\"torque\":");
        out.enabled = resp.find("\"enabled\":true") != std::string::npos;
        return true;
    }

    std::vector<std::string> list_joint_names(const std::string& robot) {
        std::string req = "{\"cmd\":\"list_joints\",\"robot\":\"" + esc(robot) + "\"}";
        std::string resp = send(req);
        std::vector<std::string> names;
        if (!ok(resp)) return names;
        const std::string needle = "\"name\":\"";
        std::string::size_type pos = 0;
        while ((pos = resp.find(needle, pos)) != std::string::npos) {
            pos += needle.size();
            std::string::size_type end = resp.find('"', pos);
            if (end == std::string::npos) break;
            names.push_back(resp.substr(pos, end - pos));
            pos = end + 1;
        }
        return names;
    }

    double get_time() {
        std::string resp = send("{\"cmd\":\"get_time\"}");
        if (!ok(resp)) return 0.0;
        return number_after(resp, "\"time\":");
    }

    void log(const std::string& message) {
        std::string req = "{\"cmd\":\"log\",\"message\":\"" + esc(message) + "\"}";
        send(req);
    }

    /// Pause this program (animation loops: sleep between frames so the
    /// host is not flooded with requests).
    void sleep_ms(int ms) const {
        std::this_thread::sleep_for(std::chrono::milliseconds(ms));
    }

  private:
    std::string last_error_;

    static std::string esc(const std::string& s) {
        std::string out;
        out.reserve(s.size());
        for (char c : s) {
            if (c == '"' || c == '\\') out += '\\';
            out += c;
        }
        return out;
    }

    static std::string num(double v) {
        char buf[64];
        std::snprintf(buf, sizeof(buf), "%.17g", v);
        return buf;
    }

    bool set_motor_value(const char* cmd, const std::string& robot,
                         const std::string& joint, double value) {
        std::string req = std::string("{\"cmd\":\"") + cmd + "\",\"robot\":\"" + esc(robot) +
                          "\",\"joint\":\"" + esc(joint) + "\",\"value\":" + num(value) + "}";
        return ok(send(req));
    }

    std::string send(const std::string& request) {
        std::fputs(request.c_str(), stdout);
        std::fputc('\n', stdout);
        std::fflush(stdout);
        char buf[8192];
        if (std::fgets(buf, sizeof(buf), stdin) == nullptr) {
            last_error_ = "transport closed";
            return "";
        }
        return std::string(buf);
    }

    bool ok(const std::string& resp) {
        if (resp.find("\"ok\":true") != std::string::npos) return true;
        std::string::size_type pos = resp.find("\"error\":\"");
        if (pos != std::string::npos) {
            pos += 9;
            std::string::size_type end = resp.find('"', pos);
            last_error_ = end == std::string::npos ? resp.substr(pos) : resp.substr(pos, end - pos);
        } else {
            last_error_ = "no response from Engineer host";
        }
        return false;
    }

    static double number_after(const std::string& s, const std::string& key) {
        std::string::size_type pos = s.find(key);
        if (pos == std::string::npos) return 0.0;
        return std::atof(s.c_str() + pos + key.size());
    }

    static std::string string_after(const std::string& s, const std::string& key) {
        std::string::size_type pos = s.find(key);
        if (pos == std::string::npos) return "";
        pos += key.size();
        std::string::size_type end = s.find('"', pos);
        return end == std::string::npos ? "" : s.substr(pos, end - pos);
    }
};

}  // namespace engineer
