// Demo robot program in Rust for the sample_arm URDF (File > Load Sample Robot).
// engineer-demo-rs:v1
// Build from Engineer (Programs panel, Run) or by hand:
//   rustc --edition=2021 --crate-type rlib sdk/rust/engineer.rs -o libengineer.rlib
//   rustc --edition=2021 examples/programs/demo_arm.rs --extern engineer=libengineer.rlib -o demo_arm
//
// This program loops forever sweeping every movable joint sinusoidally,
// so the arm animates continuously in the viewport. Press Stop in the
// Programs panel (or Ctrl-C by hand) to end it.
use engineer::Simulation;

fn main() {
    let mut sim = Simulation::new();

    let joints = sim.list_joint_names("sample_arm");
    sim.log(&format!(
        "demo_arm (Rust): found {} joints, sweeping them in a loop (Stop to end)",
        joints.len()
    ));

    // Animation loop: each frame (~60 fps) set every movable joint from
    // the host clock, phase-shifted so the arm flows rather than twitching.
    loop {
        let t = sim.get_time();
        sim.set_joint("sample_arm", "shoulder_yaw", 1.2 * (t * 0.7).sin());
        sim.set_joint("sample_arm", "elbow_pitch", 0.8 * (t * 0.9 + 1.0).sin());
        sim.set_joint("sample_arm", "wrist_pitch", 0.6 * (t * 1.3 + 2.0).sin());
        sim.sleep_ms(16);
    }
}
