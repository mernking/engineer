/* Demo robot program in C for the sample_arm URDF (File > Load Sample Robot).
 * engineer-demo-c:v1
 * Build from Engineer (Programs panel, Run) or by hand:
 *   clang -std=c11 -I sdk/c examples/programs/demo_arm.c -o demo_arm -lm
 *
 * This program loops forever sweeping every movable joint sinusoidally,
 * so the arm animates continuously in the viewport. Press Stop in the
 * Programs panel (or Ctrl-C by hand) to end it.
 */
#include "engineer.h"

#include <math.h>
#include <stdio.h>

int main(void) {
    engineer_sim* sim = engineer_sim_new();
    if (!sim) return 1;

    char names[16][ENGINEER_NAME_MAX];
    int count = engineer_list_joint_names(sim, "sample_arm", names, 16);
    char message[128];
    snprintf(message, sizeof(message),
             "demo_arm (C): found %d joints, sweeping them in a loop (Stop to end)", count);
    engineer_log(sim, message);

    /* Animation loop: each frame (~60 fps) set every movable joint from
     * the host clock, phase-shifted so the arm flows rather than twitching. */
    for (;;) {
        double t = engineer_get_time(sim);
        engineer_set_joint(sim, "sample_arm", "shoulder_yaw", 1.2 * sin(t * 0.7));
        engineer_set_joint(sim, "sample_arm", "elbow_pitch", 0.8 * sin(t * 0.9 + 1.0));
        engineer_set_joint(sim, "sample_arm", "wrist_pitch", 0.6 * sin(t * 1.3 + 2.0));
        engineer_sleep_ms(16);
    }
}
