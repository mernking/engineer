# Engineer — Milestones

Spike-first approach selected (Approach 1). Throwaway learning artifact; real
workspace/shared-core architecture follows once the spike validates the pipeline.

## M0 — Environment & Research (Phase 0) — DONE
- Hardware/OS inspected: Linux x86_64 (Ubuntu), Rust 1.99, clang 18, gcc, cmake, git.
- Stack validated: eframe 0.33 + wgpu 27 + roxmltree 0.20 + glam 0.29 compile and run.
- ADRs to write: physics engine (defer Rapier to Phase 6), URDF parser (urdf-rs vs roxmltree), compiler integration.

## M1 — Spike: load URDF + 3D view + joint control (Phase 1+2) — DONE
- Single crate `engineer-spike` (monolithic, throwaway).
- URDF parser (links, joints, visuals: box/cylinder/sphere).
- Forward kinematics for revolute/prismatic joints.
- wgpu render-to-texture viewport displayed in egui, orbit camera (drag).
- Joint sliders drive joint_values and re-render.
- Sample `robot.urdf` (2-DOF arm) included.

Acceptance: app launches, loads robot.urdf, displays robot, sliders move joints. (Verified: builds + runs.)

## M2 — Convert spike to thin workspace (Phase 1 proper) — DONE
- Workspace with crates: engineer-core, engineer-renderer, engineer-ui, apps/engineer-desktop.
- engineer-core: data model, URDF parsing, FK, Project save/load (JSON), AppearanceConfig, ThemeTokens.
- engineer-renderer: wgpu pipeline + mesh gen (box/cylinder/sphere).
- engineer-ui: theme application from tokens.
- engineer-desktop: eframe app with viewport, joints, appearance panel (mode + accent hex), project save/load.
- Verified: builds and runs.

## M3 — Robotics foundation (Phase 2 proper) — DONE
- URDF import via urdf-rs (meshes, inertials).
- Link/joint inspection, validation indicators (non-color).
- Multi-object world, viewport selection with accent outline.

## M4 — C++ programming (Phase 3) — DONE
- C++ SDK, compiler manager, code editor, execution isolation.

## M5 — C programming (Phase 4) — DONE
- C API + compiler.

## M6 — CLI + MCP (Phase 5) — DONE
- Shared core, headless sim, MCP tools, permission controls.

## M7 — Physics & sensors (Phase 6) — DONE
- Rapier integration, collision/contact, sensor framework.

## M8 — Engineering expansion (Phase 7) — FUTURE

## M9 — Usability perfection (in progress)
- `cargo run -p engineer-desktop` works.
- Top bar replaced with File/Edit/View menu bar.
- Open URDF/Project and Save Project As use native file dialogs (rfd).
- New Project resets workspace.

## M10 — Testing & viewport correctness (done)
- Unit tests: engineer-core (10) — URDF parsing, FK correctness, project round-trip, validation, tokens, AABB.
- Unit tests: engineer-renderer (5) — mesh gen for box/sphere/cylinder.
- Fixed: Open URDF now clears world before loading (no duplicate robots).
- Fixed: camera auto frame-fits to loaded model on startup + via File menu.
- Fixed: viewport re-registers native texture each frame + floor grid reference.

## M11 — STL mesh loading & UI restructuring (done)
- Removed default robot.urdf auto-load; models load only via File -> Open URDF.
- URDF parser now supports <mesh geometry> (STL): resolves relative mesh paths and package:// URIs.
- STL loader (ASCII + binary detection) with per-triangle normals in engineer-renderer.
- UI restructured: File/Edit/View menu bar; appearance + UI settings under Edit menu.
- Left panel tabs: Files + Placeholder. Right panel tabs: slides (joint sliders) + code (editor).
- Bottom panel: Build/Log terminal (sizable). Central panel: 3D viewport.
- All tests pass: 10 core + 6 renderer = 16 tests.

## M12 — 3D Viewport Restoration & Full Interactivity (TDD) (done)
- Identified and resolved why 3D viewport was empty and non-functional:
  * Inverted face triangle winding on boxes (top +Y, right +X, front -Z) and spheres causing backface culling to discard geometry. Fixed to rigorous CCW outward winding.
  * Added top and bottom caps to cylinders with outward normals.
  * Disabled backface culling (`cull_mode: None`) in wgpu pipeline so imported CAD STLs and thin geometry never vanish.
  * Corrected shader lighting with ambient base (0.35) and two-sided directional illumination.
  * Added modular `camera` system in `engineer-renderer` supporting orbit, pan (middle-click, right-click, or Shift+left-click), zoom (mouse wheel & touchpad), camera presets (Isometric, Top, Front, Right), and Orthographic / Perspective projections.
  * Added `scene` system with high-contrast engineering floor grid and 3D RGB coordinate axes.
  * Fixed egui CentralPanel allocation with `ui.allocate_exact_size` and High-DPI physical pixel scaling.
  * Added bundled sample 3-DOF robot model (`examples/robots/sample_arm.urdf`) auto-loaded on startup and via menu / in-viewport overlay.
  * Added floating in-viewport toolbar for instant view switching (Iso/Top/Front/Right/Fit/Persp/Ortho/Grid/Axes).
  * Comprehensive TDD test suite: 39 tests total (12 core + 23 renderer + 4 desktop), including headless WGPU offscreen rendering with pixel readback validation.

## M13 — URDF Model Mesh Resolution & Clean Project Startup (done)
- Fixed URDF mesh path resolution in `engineer-core`:
  * Resolved bug where `.parent()` was invoked twice, pointing to the grandparent directory instead of the URDF file's directory.
  * Added support for `package://<pkg>/<path>` resolving relative to URDF dir, parent directory, and package roots.
  * Added `file://` URI scheme stripping and case-insensitive file matching for Linux filesystems.
  * Added `<mesh scale="x y z"/>` parsing to `Geom::Mesh` and scaled mesh geometry in `engineer-renderer`.
  * Added Wavefront `.obj` mesh loader in addition to binary and ASCII STL loaders.
  * Added `<collision>` geometry fallback for links lacking explicit `<visual>` tags.
  * Added mesh diagnostic reporting when loading URDF models.
- Clean project startup:
  * Application starts with a clean, empty project (0 robots, 0 objects) as requested.
  * Removed intrusive centered viewport modal dialog, providing an unobstructed CAD viewport with floor grid, axes, and toolbar.
  * "Load Sample Robot" remains available on demand under the File menu.

## M14 — Foundation: Bevy + egui Desktop Shell (done)
- Workspace with 4 crates: `engineer-core`, `engineer-scene`, `engineer-ui`, `apps/engineer-desktop`.
- `engineer-core` (no bevy/egui deps):
  - Color maths: `Rgba` with WCAG relative luminance, contrast ratio, lighten/darken, hex parse, `ensure_contrast`.
  - Semantic theme tokens: `ThemeMode` (Dark/Light/System), `ThemeTokens` with 18 tokens, accent variant derivation.
  - Versioned project model: `Project` with `schema_version=1`, `Appearance`, JSON round-trip tests.
- `engineer-scene` (Bevy plugin):
  - `OrbitCamera` with presets (Isometric, Top, Front, Right), pan/zoom/frame, pitch clamping.
  - Floor grid (1m minor, 10m major) and RGB axes via gizmos.
  - `SceneTheme` resource mapping tokens to Bevy colors.
  - `ViewportTarget`: Bgra8UnormSrgb render target, physical pixel sizing, Msaa::Off.
- `engineer-ui` (egui panels):
  - `apply_theme`: maps tokens to egui `Visuals` (panel, widget, text, selection, warning/error).
  - Application shell: menu bar, resizable left/right/bottom panels, central panel, status bar.
  - Settings window: theme mode selector, accent hex input + presets, contrast warning, reset.
  - Layout persistence: `LayoutState` (panel widths, open flags) serialized to config dir.
- `engineer-desktop`:
  - Bevy app with two cameras: WindowCamera (egui context) + ViewportCamera (render target).
  - Viewport bridge: `ViewportBridge` prepares texture, registers with egui, handles resize.
  - `AppState`: project, tokens, ui_state, selection, console log.
  - File operations: New/Open/Save/SaveAs via rfd (stubbed), layout auto-save.
- Tests: 47 total (26 core + 15 scene + 4 ui + 2 desktop).
- ADR-0003: Viewport Texture Bridge recorded.

## M15 — URDF + FK + Joint Control (done)
- `engineer-core`: Robot/Link/Joint/Geom/Inertial model (Z-up URDF
  convention), `Project.robots` with serde default (schema stays 1, legacy
  files load), URDF import via urdf-rs (collision fallback, `package://` /
  `file://` mesh resolution, mesh scale, diagnostics), forward kinematics
  with limit clamping + typed errors, STL (ASCII+binary) and OBJ loaders,
  bounding-sphere raycast picking.
- `engineer-scene`: spawns link meshes (box/cylinder/capsule/sphere/STL/OBJ)
  from FK transforms — URDF cylinder Z-axis corrected to Bevy Y — with
  per-visual materials, accent selection highlight, multi-robot world
  offsets, and `JointValues` keyed `"{robot}/{joint}"`.
- `engineer-ui`: Scene Explorer tree (World → robots → links/joints),
  Properties panel (identity, geometry, mass, world position, joint
  limits) with joint sliders + locks.
- `engineer-desktop`: File → Open URDF / Open Project / Save / Save As
  (rfd dialogs), Load Sample Robot, viewport click-picking via ray-cast
  from the egui pointer, Fit frames the whole scene, unique robot naming.
- Sample: `examples/robots/sample_arm.urdf` (3-DOF arm).
- Fixed: panels default open (LayoutState manual Default) + View-menu
  panel toggles; Settings menu now routes through a real menu action.
- Tests: core 58, scene 21 (incl. headless FK spawn test), ui 9, desktop 9 = 97.

## M16 — Timeline (done)
- `engineer-core`: `Timeline`/`Keyframe` — sorted keyframes of joint-value
  snapshots, replace-on-same-time, linear sampling (a joint missing on one
  side holds its value). `Project.timeline` with serde default.
- `engineer-ui`: bottom panel tabs (Console | Timeline); transport
  (Play/Pause, Stop), playhead scrubber, speed slider, keyframe chips with
  jump + remove, Add-keyframe-at-playhead.
- `engineer-desktop`: looping playback drives `JointValues` from the
  timeline sample each frame; scrub/stop apply samples immediately;
  playhead/speed are UI state, keyframes save with the project.
- Tests: timeline sampling/round-trip (core), playhead wrap + sample
  application (desktop).

## M17 — IK + Six-Axis Arm (done)
- `engineer-core`: position-only IK — damped-least-squares on a numeric
  Jacobian with limit-aware probing, per-joint step clamping, chain-only
  motion, residual/converged reporting. Orientation is out of scope.
- Sample: `examples/robots/sample_6dof_arm.urdf` (yaw, shoulder, elbow,
  wrist roll, wrist pitch, tool roll).
- `engineer-scene`: IK target gizmo (accent sphere + line to the end link),
  `OrbitCamera::screen_axes` for screen-space manipulation.
- `engineer-ui`: IK section in Properties (enable, target-link picker,
  XYZ drag values, Solve, residual readout); Alt+drag in the viewport
  moves the target on the view plane.
- `engineer-desktop`: solve-on-release and Solve button write joint values
  through the same clamped path as sliders; results logged to console.
- Tests: IK convergence on planar arm + 6-DOF sample, limit respect,
  unreachable handling, desktop end-to-end solve.

## M18 — UI Completeness (done)
- Appearance sources: application preferences (persisted `ui_prefs.json`:
  mode, accent, intensity, density, viewport settings) vs project
  appearance, used only with the explicit override toggle. Settings
  window edits whichever source is active and says so.
- Density: Compact/Standard/Comfortable spacing + row heights via
  `apply_theme` metrics (visual language unchanged).
- Monochrome intensity: surface/border separation from the background
  (text/accent untouched, contrast cannot regress).
- Viewport settings: grid contrast (alpha scale), selection outline
  strength (emissive factor), overlay opacity (toolbar frame), rendering
  quality (shadow toggle).
- Robustness fix along the way: explicit `PrimaryEguiContext` on the
  window camera (auto-attach flipped to the viewport camera after a
  rebuild → black window). See ADR-0004.
- Tests: intensity contrast/order (core), prefs clamp/round-trip +
  density metrics/spacing (ui), override resolution (desktop).

## M18.1 — Preferences dialog, textured-off default, explorer folders (done)
- Preferences dialog (SolidCraft-style): sidebar categories
  (General/Layout/Graphics), search filter, section headers, bottom bar
  (Restore page defaults | Cancel/Apply/OK) with true preview semantics —
  edits live in a session model, Cancel discards, Apply commits.
- General page: Appearance section, Profiles (save named setups to
  `profiles/*.json`, list/select/load, Import), Project appearance
  override toggle with active-source hint.
- Textured materials OFF by default: links render as flat grayscale
  boxes; Graphics > Textured materials enables URDF colors/finishes.
- Scene Explorer: each imported URDF is a folder (painted folder icon)
  containing its links/joints, file-manager style.
- Tests: 125 total (core 74, scene 22, ui 16, desktop 13), zero warnings.

## M19 — C++ Programming Environment (done)
- Universal motor model in core: every movable joint is a motor
  (`MotorMode` disabled/position/velocity/torque on `Joint`,
  `MotorState` with limit+velocity-cap clamped integration). Prismatic
  joints are linear motors of the same shape; fixed joints explicitly
  are not motors.
- `engineer-core::programming`: compiler discovery (env override +
  PATH), `build_program` with structured diagnostics, and `Runtime` —
  the host side of the JSON-lines protocol (`set_joint`, `get_joint`,
  motor mode/velocity/torque/enable, `list_joints`, `log`, `get_time`).
- `sdk/cpp/engineer.hpp`: header-only C++ client; programs run as
  isolated child processes over stdio pipes. `examples/programs/
  demo_arm.cpp` drives the sample arm. Integration test compiles it
  with the real clang++ and runs it against `Runtime` over pipes.
- Desktop Programs panel (right-panel tab): file list, code editor
  (egui code_editor), Build/Run/Stop on background threads with
  poll-based completion; joint values and program logs stream into
  the viewport and console live. Demo program seeded automatically.
- Preferences > Physics skeleton: per-domain enable switches
  (Kinematics/MuJoCo/Chrono/Coupling/Firmware/Electronics/Thermal/
  Wear) persisted in `UiPreferences`, with Minimal/All-on presets.
- Tests: 141 total (core 87, scene 22, ui 17, desktop 15).
