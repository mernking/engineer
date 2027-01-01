# Engineer — Roadmap (post-M18)

Date: 2026-12-26
Status: plan. M0–M18 are done (see `MILESTONES.md`); this document plans
everything after, so each phase fits the ones before it.

## Principles (from `look_in.md`, adapted)

1. **No Rapier.** Physics is split by domain:
   - **MuJoCo** (CPU, Apache-2.0) — articulated robots, humanoids,
     contact-rich manipulation.
   - **Project Chrono** (CPU/OpenMP, BSD-3) — gears, planetary trains,
     powertrains, tracked vehicles, terrain interaction.
   They coexist; coupling (M25) comes after both run standalone.
2. **One crate per physics domain.** `engineer-core` keeps **zero**
   physics dependencies and owns the shared vocabulary, including a
   `PhysicsSolver` trait (`step(dt)`, `get_state`, `set_input`, `name`).
   Only `engineer-coupling` imports multiple solvers. No giant
   feature-flag crate (ADR-0002's "split when it earns it" rule).
3. **CPU-first, deterministic.** Fixed physics timestep independent of
   rendering; lockstep/virtual-clock where firmware is involved.
4. **The agent is a first-class citizen** (Phase 5, M21): an internal
   AI agent that can drive the whole system — import models, pose
   joints, write and compile controller programs, run them, take
   viewport screenshots, and inspect results — over Anthropic or any
   OpenAI-compatible API with the user's own key. The same tool
   registry backs the external MCP server (M22), so internal and
   external agents share one capability surface.
5. **Accuracy claims need tests.** Every physics milestone validates
   against analytical references (`note.md` §9.3). No "physically
   accurate" without a number.
6. **Every joint is a motor.** A joint is never just a hinge: each
   movable joint (revolute, continuous, prismatic) exposes one uniform
   actuator surface — position / velocity / torque modes, limits,
   enable — identical from the joint sliders, the C/C++ SDK (`set_joint`
   / new `motor_*` calls), the AI agent tools, and every physics backend
   (FK kinematic mode now; MuJoCo/Chrono actuators later). Prismatic
   joints are linear motors of the same shape. Fixed joints report
   "not a motor" explicitly instead of failing obscurely.
7. **Every physics domain is optional, in Settings.** Preferences >
   Physics lists each domain (Kinematics, MuJoCo, Chrono, Firmware/MCU,
   Electronics, Thermal/EM, Wear, Coupling) with an enable switch and
   its own settings section. A disabled domain is not loaded, not
   stepped, and reports "disabled" to tools/agent instead of erroring
   cryptically — so a low-end machine runs FK + programming + agent
   with heat/MCU/electronics off, and enables domains as needed.
8. **Lightweight stack (2027-01-01).** Bevy was removed: the viewport
   is a small custom wgpu renderer (`engineer-renderer`, ported from
   the `swarm-ui-author` branch) hosted by eframe/egui. Rationale:
   Bevy's ECS/render stack dominated build times and binary size for
   what this app actually uses (one viewport, meshes, picking). Core,
   UI, physics, agent, CLI, and MCP are untouched by the swap.

## M19 — C++ programming environment (Phase 3)

First slice of user programming; everything the agent in M21 compiles
and runs goes through this path.

- `sdk/cpp/engineer.hpp` — C++ client SDK. Programs run as isolated
  child processes and talk to Engineer over a JSON-lines pipe:
  `set_joint`, `get_joint`, `get_time`, `log`, `sleep`-until-sim-time.
  (Chosen over in-process FFI: a crashing or looping user program can
  never take the desktop down — `note.md` §7.4.)
- **Motor API for every joint** (principle 6): `motor_set_mode`
  (position/velocity/torque), `motor_set_position`,
  `motor_set_velocity`, `motor_set_torque`, `motor_get_state`,
  `motor_set_enabled`, backed by one core actuator model
  (mode + limits + effort/velocity caps) shared with the sliders and,
  later, the physics backends. Prismatic joints use the same calls in
  metres/newtons.
- `engineer-core::programming` — compiler discovery (clang++/g++),
  build to a per-project `builds/` dir, structured diagnostics
  (file/line/message), run/stop with timeout, output capture.
- Desktop: Programs panel (file list under `programs/cpp/`, editor with
  line numbers + syntax tint from theme tokens, Build/Run/Stop,
  build output in Console). Bundled example `programs/cpp/demo_arm.cpp`.
- Tests: SDK compile-and-run against an in-process fake runtime;
  compiler-missing and compile-error paths.

## M20 — C programming environment (Phase 4)

- `sdk/c/engineer.h` — the same protocol as a plain C API
  (`engineer_sim_t`, `engineer_set_joint(...)`, …). No second runtime:
  the C header is a thin wrapper over the same JSON-lines transport.
- Editor/compiler switch to C (`clang`/`gcc`), `programs/c/` examples.
- Tests: C example compiles and drives a joint through the fake runtime.

## Programming languages — Python + Rust (M19/M20 follow-up, done)

Same JSON-lines transport, four SDKs (`sdk/cpp`, `sdk/c`, `sdk/python`,
`sdk/rust`), looping `demo_arm` in each, and a generated per-robot
control file in every language (`<robot>.cpp/.c/.py/.rs`). Python builds
via `py_compile` + shebang copy (SDK module copied beside the program);
Rust builds compile `sdk/rust/engineer.rs` to an rlib and link with
`--extern` (no Cargo). Compiler overrides: `ENGINEER_PYTHON`,
`ENGINEER_RUSTC`.

Controllers are **user-created, never automatic** (Webots-style):
right-click a robot in the Scene Explorer → Create controller wizard
(language + name) writes `programs/controllers/<robot>/<file>` from the
per-language templates and opens it in a VSCode-style editor tab
(closable, scrollable tabs; Build/Run/Stop toolbar above the editor;
open-externally for IDEs). Robot context menu also offers rename,
URDF export (`core::export_robot_urdf`), and delete. Explorer section
icons are Lucide-derived painter shapes (`assets/icons/`, ISC).

## M21 — Internal AI agent (Phase 5, first half)

The agent the user talks to in natural language ("bring the sample arm
to the box, screenshot it, write a controller that waves").

New crate **`engineer-agent`**:

- **Providers** behind one trait:
  - `OpenAiCompat` — `POST {base_url}/chat/completions` (OpenAI,
    OpenRouter, local Ollama/vLLM, …) with tool calling.
  - `Anthropic` — Messages API (`x-api-key`, `anthropic-version`,
    `tool_use` blocks).
  - Config lives in Preferences > Assistant: provider preset, base URL,
    model, API key. Key resolution: `ENGINEER_AI_API_KEY` env var wins,
    else the prefs field (stored locally in `ui_prefs.json` — never in
    project files, never logged; UI warns it is plaintext on disk).
- **Loop** on a worker thread (blocking `ureq` HTTP; the UI never
  blocks). Tool calls are dispatched to the main thread over a channel
  and executed against `AppState`; results return over the reply
  channel. Stop button cancels between turns.
- **Tools v1** (schemas shared with MCP in M22):
  `scene.get_state`, `scene.list_robots`, `scene.import_urdf`,
  `robot.set_joint`, `robot.set_joints`, `robot.get_joints`,
  `timeline.add_keyframe/play/pause/scrub`,
  `ik.solve`, `viewport.screenshot` (Bevy `Screenshot` of the viewport
  image → PNG → vision input; temp file removed after send),
  `program.list/read/write`, `program.compile`, `program.run`
  (bounded, gated), `project.save/open`, `console.read_log`.
- **Permissions**: Ask (confirm each write/compile/run) / Auto (allow
  reads, screenshots, joint moves; confirm compile/run) / Full.
  Default Ask. Every tool call is logged in the panel with icon+text.
- **UI**: Preferences > Assistant category (provider/base URL/model/
  key/permission mode); Agent tab beside Console/Timeline in the
  bottom panel (transcript, input, Send/Stop, tool-call entries).
- Tools respect domain switches (principle 7): a tool needing a
  disabled domain returns a structured "disabled in Settings" result
  the agent can relay, never a crash or a silent no-op. Motor tools
  (`motor.set_mode/position/velocity/torque/enable`) cover every
  movable joint uniformly.

## M22 — CLI + MCP (Phase 5, second half)

- `apps/engineer-cli` (clap): `project create/validate`, `robot
  import/inspect`, `build --language cpp|c`, `simulation run/validate/
  export`, `agent run "<task>"` headless. Same tool registry as M21,
  executed against a headless core simulation (FK + programming
  runtime, no renderer).
- `apps/engineer-mcp`: stdio MCP server exposing the same tools plus
  project/robot resources, with the same permission model
  (read-only vs mutating vs execution tiers).

## M23 — Physics foundation + MuJoCo

- `engineer-core`: `PhysicsSolver` trait + shared `State`/`Input` types
  (per `look_in.md` sketch). Kinematic FK mode remains the default
  until a solver is activated per robot.
- New crate **`engineer-mujoco`**: FFI to system/vendored MuJoCo (CPU).
  Minimal URDF→MJCF conversion (links, joint types/limits, inertial,
  position/velocity actuators, gravity, ground contact). Viewport
  renders solver state when physics is active for a robot.
- Tests: free-fall, pendulum period vs analytic, joint-limit stop.
- Settings: Preferences > Physics > MuJoCo section (enable switch,
  timestep, solver iterations) — persisted, on by default only after
  this milestone lands; disabled = crate not loaded.

## M24 — Project Chrono (mechatronics)

- New crate **`engineer-chrono`**: FFI (cxx/bindgen) to a CPU build of
  Chrono core + vehicle subset (no CUDA/MKL). Gear/planetary
  constraints, tracks + SCM terrain later.
- URDF/mechanism elements map to Chrono joints/linksys where supported;
  unsupported elements are diagnostics, never silent drops.
- Tests: gear pair ratio, shaft torsion sanity, straight-line track.
- Settings: Preferences > Physics > Chrono section (enable switch,
  OpenMP thread count, timestep). Gear/motor couplings use the same
  universal motor surface (principle 6): a gear joint's driver shaft
  is a motor like any other.

## M25 — Coupling (Chrono ↔ MuJoCo)

- New crate **`engineer-coupling`** (only multi-solver importer):
  master clock, fixed macro-step.
  Stage 1 (no contact): shared clock + coordinate frame, pose exchange
  at render rate. Stage 2 (point contact): iterative Gauss–Seidel
  force exchange at 1 kHz macro-step, MuJoCo `mocap` interface body.
  FMI 3.0 wrappers where the engines support them natively.
- Test: humanoid hand pushes a vehicle-mounted payload (simplified
  fixture) converges without divergence.

## M26 — Firmware lockstep

- New crate **`engineer-firmware`**: QEMU-based lockstep co-simulation
  (Espressif QEMU for ESP32, Renode for STM32/AVR), following the
  mcu-mujoco-lockstep pattern: 40–200 µs macro-step, firmware PWM →
  actuator torque, encoder → SPI/UART feedback, virtual clock only.
- A program written in the M19 editor can target either the simulated
  robot (host process) or the emulated MCU (lockstep), same SDK shape.
- Test: small C firmware blinking/driving a joint in lockstep.
- Settings: Preferences > Physics > Firmware/MCU section (enable
  switch, backend choice, macro-step µs). Off = no emulator process,
  firmware tools report disabled.

## M27 — Multi-physics expansion

- **`engineer-circuit`**: ngspice (subprocess pipes) for circuit/power;
  Chrono::Electronics where it fits.
- **`engineer-elmer`**: Elmer FEM (thermal/EM/structural) as a slow-loop
  subprocess (100 ms–1 s) coupled via elapsed-time interpolation
  (preCICE evaluation in this milestone; adopt if it earns its keep).
- **`engineer-wear`**: Archard wear callback + reduced 2D EHL
  (Reynolds) — the one piece with no off-the-shelf tool. Full 3D TEHL
  is explicitly out of scope (does not exist in open source).
- Slow/fast loop architecture from `look_in.md`: fast loop
  (Chrono/MuJoCo/ngspice/firmware) ↔ slow loop (Elmer/wear).
- Settings: Preferences > Physics gets Electronics (ngspice on/off,
  timeout), Thermal/EM (Elmer on/off, slow-loop interval), and Wear
  (on/off, wear-rate scale) sections — each domain independently
  switchable so a weak machine can run kinematics + MuJoCo only.

## M28 — Engineering expansion (Phase 7)

New domain crates as they earn their boundary (mechanical, electrical,
embedded, control, virtual commissioning presets), each behind the
`PhysicsSolver`/tool surfaces above — no rewrites of M19–M27.

## Preferences structure (target)

The Preferences dialog (M18.1) grows one category per concern; each
physics domain owns its section under Physics (principle 7):

```
General      Appearance · Profiles · Project appearance   (M18.1, exists)
Layout       Density · Panels · Reset layout               (M18.1, exists)
Graphics     Viewport · Textured materials                 (M18.1, exists)
Physics      Kinematics (FK) · MuJoCo · Chrono · Coupling
             Firmware/MCU · Electronics · Thermal/EM · Wear
             └ each: enable switch + that domain's own settings
Assistant    Provider · base URL · model · API key · permissions (M21)
```

Domain switches persist in `UiPreferences` (`domain_enabled`), are
applied at startup and on change, and gate solver loading, stepping,
and tool availability — never just hiding a label.

## Crate map (target)

```
apps/    engineer-desktop (exists) · engineer-cli (M22) · engineer-mcp (M22)
crates/  engineer-core (exists; +PhysicsSolver trait M23, +programming M19)
         engineer-scene (exists) · engineer-ui (exists)
         engineer-agent (M21) · engineer-mujoco (M23) · engineer-chrono (M24)
         engineer-coupling (M25) · engineer-firmware (M26)
         engineer-circuit / engineer-elmer / engineer-wear (M27)
sdk/     cpp/ (M19) · c/ (M20)
```

Sequencing rule: a crate is created in the milestone that first needs
it, not before (ADR-0002). The trait in M23 is designed so M21's tool
registry and M22's MCP gain physics tools by registering solvers, not
by rewiring.
