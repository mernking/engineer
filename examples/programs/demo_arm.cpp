// Demo robot program for the sample_arm URDF (File > Load Sample Robot).
// Build from Engineer (Programs panel) or by hand:
//   clang++ -std=c++17 -I sdk/cpp examples/programs/demo_arm.cpp -o demo_arm
#include "engineer.hpp"

#include <string>

int main() {
    engineer::Simulation sim;

    auto joints = sim.list_joint_names("sample_arm");
    sim.log("demo_arm: found " + std::to_string(joints.size()) + " joints");

    // Shoulder to a quarter turn in position mode.
    if (!sim.set_joint("sample_arm", "shoulder_yaw", 0.5)) {
        sim.log("demo_arm: set_joint failed: " + sim.last_error());
        return 1;
    }

    // elbow in velocity mode
    if (!sim.set_motor_mode("sample_arm", "elbow_pitch", "velocity") ||
        !sim.set_velocity("sample_arm", "elbow_pitch", 0.25)) {
        sim.log("demo_arm: motor command failed: " + sim.last_error());
        return 1;
    }

    engineer::MotorState elbow;
    if (sim.get_motor("sample_arm", "elbow_pitch", elbow)) {
        sim.log("demo_arm: elbow mode=" + elbow.mode);
    }
    sim.log("demo_arm: done");
    return 0;
}
