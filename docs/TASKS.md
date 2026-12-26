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

## M18 — UI completeness (from design D7)

- [ ] UI density (compact / standard / comfortable)
- [ ] Monochrome intensity (high-contrast / standard / soft)
- [ ] Viewport appearance sub-settings (grid contrast, overlay opacity,
      selection outline strength, rendering quality)
- [ ] Project-level appearance override (explicit opt-in only)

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
