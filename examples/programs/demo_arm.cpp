// Demo robot program for the sample_arm URDF (File > Load Sample Robot).
// engineer-demo:v2
// Build from Engineer (Programs panel, Run) or by hand:
//   clang++ -std=c++17 -I sdk/cpp examples/programs/demo_arm.cpp -o demo_arm
//
// This program loops forever sweeping every movable joint sinusoidally,
// so the arm animates continuously in the viewport. Press Stop in the
// Programs panel (or Ctrl-C by hand) to end it.
#include "engineer.hpp"

#include <cmath>
#include <string>

int main() {
    engineer::Simulation sim;

    auto joints = sim.list_joint_names("sample_arm");
    sim.log("demo_arm: found " + std::to_string(joints.size()) +
            " joints, sweeping them in a loop (Stop to end)");

    // Animation loop: each frame (~60 fps) set every movable joint from
    // the host clock, phase-shifted so the arm flows rather than twitching.
    for (;;) {
        double t = sim.get_time();
        sim.set_joint("sample_arm", "shoulder_yaw", 1.2 * std::sin(t * 0.7));
        sim.set_joint("sample_arm", "elbow_pitch",
                      0.8 * std::sin(t * 0.9 + 1.0));
        sim.set_joint("sample_arm", "wrist_pitch",
                      0.6 * std::sin(t * 1.3 + 2.0));
        sim.sleep_ms(16);
    }
}
