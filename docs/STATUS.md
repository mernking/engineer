# Engineer — Status

Last updated: 2026-12-26
Current milestone: **M24 — Project Chrono** (next; M23 MuJoCo complete — see `docs/ROADMAP.md`)
State: M18 complete (incl. Preferences dialog, textured-off default, explorer folders), M19 starting

## Where we are

The repository was reset on 2026-11-29 (`the reset`). Everything except `docs/`
was deleted. We are rebuilding from zero with Bevy for 3D and egui for the
interface, keeping `docs/note.md` as the product specification.

## Done

- M0–M13 of the old build (see `docs/MILESTONES.md`) — historical, code deleted.
- Rebuild design approved: `docs/superpowers/specs/2026-11-29-engineer-rebuild-design.md`
- ADR-0001: Bevy hosts, egui is the chrome, viewport renders to a texture.
- ADR-0002: three-crate layout, renderer-agnostic core.
- `note.md` amended where it named wgpu directly.
- **M14 — Foundation** (complete):
  - Workspace + `.gitignore`
  - `engineer-core`: project model, design tokens, contrast maths (WCAG)
  - `engineer-scene`: camera rig, grid, axes, scene theme resource
  - `engineer-ui`: theme application, shell panels, settings window
  - `engineer-desktop`: Bevy app, viewport texture bridge, AppState
  - Tests: core tokens/contrast/project round-trip, scene smoke, UI mapping (47 tests)
  - ADR-0003: viewport texture bridge
- **M14.1 — Bridge correction** (complete):
  - Viewport image resized in place; camera input from egui response;
    floating toolbar; status bar + real console; layout saved on change only.
- **M15 — URDF + FK + Joint Control** (complete):
  - `engineer-core`: `Robot`/`Link`/`Joint`/`Geom` model, `Project.robots`
    (serde default, schema still 1), URDF import via urdf-rs with mesh
    resolution + diagnostics, forward kinematics with limit clamping,
    STL/OBJ loaders, sphere raycast picking.
  - `engineer-scene`: robot spawning (primitives + STL/OBJ meshes, URDF
    cylinder Z-axis fix), FK-driven transforms, accent selection highlight,
    multi-robot layout offsets, camera Fit to scene bounds.
  - `engineer-ui`: Scene Explorer tree (robots → links/joints), Properties
    panel with joint sliders + locks, world position readout.
  - `engineer-desktop`: Open URDF / Open Project / Save / Save As via rfd,
    Load Sample Robot, viewport click-picking, joint edits clamped.
  - Sample: `examples/robots/sample_arm.urdf` (3-DOF arm).
  - Panel-default bug fixed: LayoutState defaults now open all panels;
    View menu toggles panels.
- **M15 core committed** (`5751f24`); scene/UI/desktop in the M15 commit.

## In progress

M21 complete (internal AI agent: providers, tool loop, desktop tools,
permission tiers with approval prompt, Agent panel). M22 complete
(headless executor + CLI + MCP over the same tool registry). M23
complete (PhysicsSolver trait, URDF→MJCF, MuJoCo backend, Physics >
MuJoCo settings, viewport solver stepping). Next: M24 (Project Chrono).

State: M19 complete (C++ programming: universal motor API, SDK, Programs panel
with live animation loop, per-URDF control files). M20 complete (C SDK
over the same transport, C mode in the Programs panel). Python + Rust
SDKs complete. Controllers/editor rework complete: user-created
controllers via Explorer wizard, VSCode-style tabs + toolbar, Lucide
icons, URDF export. See `docs/TASKS.md` / `docs/ROADMAP.md`.

## Next

- Post-M18: C++/C programming environment, CLI, MCP (phases in `note.md`); Steam Audio ADR.

## Known risks

- The viewport texture bridge is the highest-risk piece of M14. Rules are in
  the design doc (D2); fallback is window-rendered 3D with egui overlaid.
- Bevy compile times. Dev profile uses `dynamic_linking`.

## How to run

```bash
cargo run -p engineer-desktop
cargo test --workspace
```