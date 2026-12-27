# Demo robot program in Python for the sample_arm URDF (File > Load Sample Robot).
# engineer-demo-py:v1
# Build from Engineer (Programs panel, Run) or by hand:
#   PYTHONPATH=sdk/python python3 examples/programs/demo_arm.py
#
# This program loops forever sweeping every movable joint sinusoidally,
# so the arm animates continuously in the viewport. Press Stop in the
# Programs panel (or Ctrl-C by hand) to end it.
import math

from engineer import Simulation


def main():
    sim = Simulation()

    joints = sim.list_joint_names("sample_arm")
    sim.log(f"demo_arm (Python): found {len(joints)} joints, sweeping them in a loop (Stop to end)")

    # Animation loop: each frame (~60 fps) set every movable joint from
    # the host clock, phase-shifted so the arm flows rather than twitching.
    while True:
        t = sim.get_time()
        sim.set_joint("sample_arm", "shoulder_yaw", 1.2 * math.sin(t * 0.7))
        sim.set_joint("sample_arm", "elbow_pitch", 0.8 * math.sin(t * 0.9 + 1.0))
        sim.set_joint("sample_arm", "wrist_pitch", 0.6 * math.sin(t * 1.3 + 2.0))
        sim.sleep_ms(16)


if __name__ == "__main__":
    main()
