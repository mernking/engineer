// controller.cpp - C++ robot controller for Engineer
//
// Drives every joint of the loaded robot through a slow sine sweep so you can
// verify that import + scene building + TCP control all work together.
//
// Build:
//   clang++ -std=c++17 -I sdk/cpp controller.cpp -o /tmp/eng_controller
// Run (from the project dir, with the desktop app running):
//   ENGINEER_PORT=$(cat /tmp/engineer.port) /tmp/eng_controller

#include "engineer.hpp"
#include <iostream>
#include <cmath>
#include <thread>
#include <chrono>

int main() {
    engineer::connect();

    int n = engineer::joint_count();
    std::cerr << "controller: " << n << " joints" << std::endl;
    if (n == 0) {
        std::cerr << "controller: no joints to drive" << std::endl;
        return 0;
    }

    /* Sweep every joint through a small sine wave so motion is visible. */
    const float amp = 0.6f;   /* radians */
    const float freq = 0.5f;  /* hz */
    for (int step = 0; step < 400; step++) {
        double t = step * 0.02;
        for (int i = 0; i < n; i++) {
            float pos = amp * std::sin(2.0f * 3.14159265f * freq * (float)t + (float)i);
            engineer::set_joint_pos(i, pos);
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(20));
    }

    /* Return joints to zero. */
    for (int i = 0; i < n; i++) {
        engineer::set_joint_pos(i, 0.0f);
    }

    std::cerr << "controller: done" << std::endl;
    return 0;
}
