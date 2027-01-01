# Engineer — Task Tracker

Last updated: 2026-11-29 (session 2)
Rule: every task ends with tests green, a commit, and this file updated.

## Current state

- M14 Foundation committed (`852a984`, `f6f147a`) — 47 tests pass.
- Working tree had an uncommitted bridge refactor on top of M14. It compiles
  but is flawed (fixed 1280×720 viewport image, no resize, duplicate lights,
  two competing viewport images, layout saved to disk every frame).
  Fixing that now as "M14.1" before M15.

## M14.1 — Bridge correction (done 2026-12-23)

- [x] Viewport image resized in place to the central panel (physical px),
      one handle for the camera target and the egui texture
- [x] Remove duplicate lights (app.rs spawn_lights vs scene spawn)
- [x] Remove orphan `ViewportTarget` creation in `init_app_state`
- [x] Layout persisted only when it changes (not every frame)
- [x] Camera input from egui: left-drag orbit, middle/right/Shift-drag pan,
      wheel zoom (via the viewport `Response`, per design D2)
- [x] Viewport toolbar: Iso / Top / Front / Right / Fit / Persp-Ortho / Grid / Axes
- [x] Status bar actually shown (panel order: menu, status, console, sides, central)
- [x] Console panel shows real log lines (icon + text, never colour alone)
- [x] Zero compiler warnings in the workspace
- [x] Smoke-run the app (20 s, window + egui + Vulkan init, no panic); commit
- Tests: 54 passing. Note: a corrupt-artifact link error after the
  interrupted session cleared with `cargo clean -p bevy_ecs ...`.

## M15 — URDF + FK + joint control (done, pending final test run at time of writing)

Domain (`engineer-core`, no bevy/egui):
- [x] `robot` module: `Robot`, `Link`, `Joint`, `JointKind`, `Geom`
      (Box/Cylinder/Sphere/Mesh), `Inertial`, `Visual`
- [x] `Project.robots: Vec<Robot>` with `#[serde(default)]` (schema stays 1)
- [x] URDF import via `urdf-rs`: links, joints, limits, axes, visuals,
      collisions fallback, mesh path resolution (`package://`, relative),
      mesh scale, diagnostics surfaced (not silent)
- [x] FK: `fk::compute(&robot, joint_values) -> HashMap<LinkId, Isometry3>`
      using `glam` (core depends on glam, never on bevy)
- [x] Joint limits clamped in FK input; validation (unknown joint, cycle,
      missing parent) returns typed errors with tests
- [x] STL (ASCII + binary) and OBJ mesh loaders in core or scene
- [x] Tests: URDF parse of sample arm, FK at known angles (0°, 90°),
      prismatic joint, limit clamp, project round-trip with a robot

Scene (`engineer-scene`):
- [x] Spawn link meshes from FK transforms; update transforms on joint change
- [x] Materials per theme (grayscale + accent for selection)
- [x] Selection: ray-cast from the egui pointer (bevy picking is unusable
      behind egui, design D2), accent highlight, click in Explorer selects too
- [x] Frame camera to the loaded robot ("Fit")

UI (`engineer-ui` + desktop):
- [x] Scene Explorer: World → robots → links/joints tree, select on click
- [x] Properties panel: selected link/joint identity, transform, limits
- [x] Joint sliders with value readout, limits, enable/disable per joint
- [x] File → Open URDF (rfd), File → Load Sample Robot, console diagnostics
- [x] `examples/robots/sample_arm.urdf` (3-DOF arm, primitive geometry)
- [x] Open URDF adds a robot to the world (multi-robot, unique names); project save/load keeps robots
- [x] Commit per coherent step; update STATUS + MILESTONES

## M16 — Timeline (done, pending final test run at time of writing)

- [x] Keyframe model in core (time, joint values), serde round-trip
- [x] Timeline panel: scrub, play/pause, speed, add/remove keyframes
- [x] Playback interpolates joint values; FK follows

## M17 — IK + six-axis arm (done, pending final test run at time of writing)

- [x] IK solver (Jacobian or CCD) in core with tests against FK
- [x] Six-axis arm sample model; target gizmo in viewport
- [x] Joint-space limits respected by the solver

## M18 — UI completeness (done)

- [x] UI density (compact / standard / comfortable)
- [x] Monochrome intensity (high-contrast / standard / soft)
- [x] Viewport appearance sub-settings (grid contrast, overlay opacity,
      selection outline strength, rendering quality)
- [x] Project-level appearance override (explicit opt-in only)

## M19 — C++ programming environment (Phase 3) — done (pending final verification commit)

- [x] `sdk/cpp/engineer.hpp` JSON-lines client SDK
- [x] Universal motor API in core + SDK: every movable joint is a motor
      (position/velocity/torque modes, limits, enable; prismatic = linear motor)
- [x] `engineer-core::programming`: compiler discovery, build, diagnostics, isolated run
- [x] Programs panel: file list, editor, Build/Run/Stop, console output
- [x] Preferences > Physics skeleton: domain enable switches persisted in
      `UiPreferences` (domains report "disabled" to tools when off)
- [x] Example program + compile/run tests (incl. missing-compiler path)
- [x] Animation loop: host stepper thread advances motors at 60 Hz
      independent of program output; demo and generated control files
      loop until Stop (Stop now kills the child; killed != error)
- [x] Per-URDF control file: every imported robot gets
      `programs/cpp/<robot>.cpp` sweeping its own joints within limits

## M20 — C programming environment (Phase 4) — done

- [x] `sdk/c/engineer.h` over the same transport
- [x] Editor/compiler C mode, examples, tests

## Programming languages — Python + Rust (M19/M20 follow-up) — done

- [x] `sdk/python/engineer.py` + `sdk/rust/engineer.rs` over the same transport
- [x] `demo_arm.py` / `demo_arm.rs` looping examples + compile/run tests
- [x] Desktop C-mode generalized: `.py`/`.rs` in the Programs panel,
      build by extension; per-robot control files in all four languages

## Controllers + VSCode-style editor (post-M20) — done

- [x] No auto-created controllers. Right-click a robot in the Explorer:
      Create controller wizard (C++/C/Python/Rust + file name) linked to
      that robot, Rename robot, Export robot as URDF, Delete robot;
      right-click a controller: Open, Open externally, Rename, Delete
- [x] Controllers live in `programs/controllers/<robot>/` and appear in
      a Controllers folder in the robot tree; clicking opens an editor tab
- [x] Editor: VSCode-style tabs (open/close/horizontally scrollable),
      fill-height editor, Build/Run/Stop/Open-externally toolbar above
      the editor, Open... menu for loose program files
- [x] Lucide (ISC) icons in the Explorer — link (links), axis-3d
      (joints), cpu (controllers); SVGs + license in `assets/icons/`

## M21 — Internal AI agent (Phase 5a) — done (desktop integration)

- [x] `engineer-agent` crate: OpenAI-compatible + Anthropic providers (user API key / env var)
- [x] Worker-thread loop; tools dispatched to main thread via channel
- [x] Tools: scene/robots/joints/timeline/IK, viewport screenshot (vision), program write/compile/run, project, console
      (screenshot returns a structured note until the renderer capture lands in M22)
- [x] Tools respect domain switches (structured "disabled in Settings" results)
- [x] Permission modes Ask/Auto/Full; Preferences > Assistant category
      (Ask parks write/exec calls with an Approve/Deny prompt in the panel)
- [x] Agent panel tab: transcript, input, Send/Stop, tool-call log

## M22 — CLI + MCP (Phase 5b) — done

- [x] `apps/engineer-cli` headless commands on the shared tool registry
      (`project create/validate/inspect`, `robot import/inspect/set-joint`,
      `build`, `simulation run/validate/export`, `agent run/tools`;
      `--json` raw output, exit codes 0/1/2)
- [x] `apps/engineer-mcp` stdio MCP server (JSON-RPC: initialize,
      tools/list, tools/call, ping), same permission tiers
- [x] Headless executor in `engineer-agent` (`headless.rs`):
      `HeadlessSession` + `execute_headless` over Project + bounded runs

## M23 — Physics foundation + MuJoCo — done

- [x] `PhysicsSolver` trait + shared State/Input types in core
- [x] `engineer-mujoco` crate: CPU MuJoCo, URDF→MJCF subset, gravity/contact/actuators
      (vendored MuJoCo 3.17 via mujoco-rs `download-dynamic-mujoco`;
      build needs `MUJOCO_DOWNLOAD_DIR`, run needs the lib on `LD_LIBRARY_PATH`)
- [x] Viewport renders solver state; analytic tests (servo target, joint-limit stop)
- [x] Preferences > Physics > MuJoCo section (enable, timestep, iterations)

## M24 — Project Chrono

- [ ] `engineer-chrono` crate: CPU Chrono core+vehicle subset (no CUDA/MKL)
- [ ] Gear constraints, mechanism import with diagnostics
- [ ] Tests: gear ratio, shaft, tracked straight-line
- [ ] Preferences > Physics > Chrono section (enable, OpenMP threads, timestep)

## M25 — Coupling Chrono ↔ MuJoCo

- [ ] `engineer-coupling`: master clock; stage 1 no-contact sync
- [ ] Stage 2: iterative force exchange (1 ms macro-step, mocap interface)
- [ ] Fixture test: hand pushes vehicle payload

## M26 — Firmware lockstep

- [ ] `engineer-firmware`: QEMU lockstep (ESP32 Espressif QEMU / Renode STM32)
- [ ] PWM→torque, encoder→SPI/UART at 40–200 µs macro-step, virtual clock
- [ ] Preferences > Physics > Firmware/MCU section (enable, backend, macro-step µs)

## M27 — Multi-physics expansion

- [ ] `engineer-circuit`: ngspice coupling
- [ ] `engineer-elmer`: FEM slow loop (thermal/EM/structural); preCICE evaluation
- [ ] `engineer-wear`: Archard + reduced 2D EHL (full 3D TEHL out of scope)
- [ ] Preferences > Physics sections: Electronics / Thermal-EM / Wear toggles + settings

## M28 — Engineering expansion (Phase 7)

- [ ] Domain crates as they earn their boundary; virtual commissioning presets

## Future / recorded, not planned yet

- **Explicit egui context** (ADR-0004): never re-enable bevy_egui's
  auto-create primary context while we have two cameras — it attaches
  to the first-found camera by archetype order.
- **Disk pressure**: `target/` reached 25G on the dev machine (100% disk).
  Duplicate-hash artifacts pruned via `/tmp/opencode/prune_deps.py`
  (keep 2 newest per crate). Re-run when builds start failing.

- **External control + audio** — see `docs/control-and extras.md`:
  room for external control support and a Steam Audio system (HRTF 3D
  positional audio, occlusion/reverb). Steam Audio is a native C library
  (Unity/Unreal/FMOD/Wwise integrations); adopting it needs its own ADR:
  licensing, bindgen surface, audio backend per OS (PipeWire/ALSA on
  Linux means a custom backend), and latency budget. Deferred until
  after M18; do not let it block desktop-first.
- Physics (Rapier) — Phase 6 in `note.md`; extracted as its own crate then.
- C++ / C robot programming, CLI, MCP — later phases in `note.md`.

## Done log

- 2026-11-29 — M14 Foundation (47 tests): workspace, core tokens/project,
  scene camera/grid/axes, ui shell/settings, desktop bridge + AppState.
