/* controller.c - C robot controller for Engineer
 *
 * Drives every joint of the loaded robot through a slow sine sweep so you can
 * verify that import + scene building + TCP control all work together.
 *
 * Build:
 *   clang -std=c11 -I sdk/c controller.c -o /tmp/eng_controller
 * Run (from the project dir, with the desktop app running):
 *   ENGINEER_PORT=$(cat /tmp/engineer.port) /tmp/eng_controller
 */

#include "engineer.h"
#include <math.h>
#include <unistd.h>

int main(void) {
    eng_connect();

    int n = eng_joint_count();
    fprintf(stderr, "controller: %d joints\n", n);
    if (n == 0) {
        fprintf(stderr, "controller: no joints to drive\n");
        return 0;
    }

    /* Sweep every joint through a small sine wave so motion is visible. */
    const float amp = 0.6f;   /* radians */
    const float freq = 0.5f;  /* hz */
    for (int step = 0; step < 400; step++) {
        double t = step * 0.02;
        for (int i = 0; i < n; i++) {
            float pos = amp * (float)sin(2.0 * 3.14159265 * freq * t + (float)i);
            eng_set_joint_pos(i, pos);
        }
        usleep(20000); /* 20 ms -> 50 Hz */
    }

    /* Return joints to zero. */
    for (int i = 0; i < n; i++) {
        eng_set_joint_pos(i, 0.0f);
    }

    fprintf(stderr, "controller: done\n");
    return 0;
}
