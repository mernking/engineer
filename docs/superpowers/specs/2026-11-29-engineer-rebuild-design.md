# Engineer — Rebuild Design (Bevy 3D + egui desktop)

Date: 2026-11-29
Status: approved approach (A), design for M14–M17
Supersedes: the pre-reset implementation (M1–M13 in `docs/MILESTONES.md`)

## Intent

Rebuild Engineer from an empty repo as a desktop-first robotics simulation
studio. egui owns every piece of interface chrome; Bevy owns the 3D world and
renders it into a texture that egui displays inside a dockable viewport panel.

The previous build proved the robotics pipeline (URDF, FK, joint control,
C/C++ programming) but its renderer was hand-written wgpu. That is now
replaced by Bevy, which brings PBR, shadows, glTF, animation clips, gizmos and
picking that we would otherwise keep reimplementing.

Why now: the old code was deleted deliberately ("the reset"). Nothing is being
preserved except the docs, which remain the product specification.

## Goals

1. A desktop application that launches on Linux first, then Windows and macOS,
   with no platform-specific code in the shell.
2. A 3D viewport that is genuinely Bevy-rendered (PBR, lights, shadows,
   grid, axes) and that composes correctly with egui panel layout.
3. A robotics domain model that has no dependency on Bevy or egui, so the CLI
   and MCP server can share it later without a renderer.
4. Monochrome interface with one configurable accent, implemented as semantic
   tokens — never ad-hoc colors in widgets.
5. Every milestone ends with tests passing, a commit, and an updated status log.

## Non-goals (for this design)

- Physics (Rapier/MuJoCo), sensors, C/C++ compilation, CLI, MCP. Those keep
  their existing phases in `note.md` and are re-attached once the desktop
  foundation is stable.
- Web/WASM deployment. Desktop first, explicitly.
- Plugin system. The workspace layout leaves room for it; we do not build it.
- Timeline and inverse kinematics beyond the milestone that introduces them.

## Anti-goals

- Running Bevy headless behind eframe (approach B). It looks cleaner on paper
  and costs a month of device/input plumbing.
- A second renderer "just in case". One rendering path, Bevy.
- Styling widgets with literal colors. If a color is not a token, it is a bug.
- Adding panels that do nothing. A panel appears when it has real content.

## Constraints

- Rust 1.99.1, edition 2024.
- `bevy 0.20`, `bevy_egui 0.43` (pins `egui 0.36`). Our egui version follows
  bevy_egui, not the newest egui release.
- `engineer-core` must not depend on `bevy*` or `egui*`.
- Low-end hardware: no expensive post-processing by default, no MSAA-by-4,
  no shadow cascades at high resolution. Target 60 fps on integrated graphics.
- Linux is the reference platform for M14; Windows/macOS are verified when a
  milestone is declared done, not per commit.

## Approaches considered

### A. Bevy hosts, egui is the chrome — CHOSEN

Bevy owns the window and the event loop. `bevy_egui` draws the interface on
top. The 3D camera renders into an `Image`, which is registered as an egui
texture and shown in the central panel. Panels dock around the image.

- Free: PBR, lights, shadows, glTF, animation, gizmos. Picking is *not* free —
  egui consumes pointer events, so selection ray-casts from the egui pointer.
- One event loop, one render device, no cross-renderer synchronisation.
- Cost: low for the shell, medium for the texture bridge. `bevy_egui` ships an
  example (`render_to_image_widget`) of the mechanism, but not of panel
  resize, DPI, input routing, or primary-context separation — see D2.

### B. eframe hosts, Bevy runs headless — REJECTED

eframe owns the window; Bevy runs in a thread on a shared wgpu device.

- Matches "an egui app" literally, and keeps egui's native menu/dialog story.
- Cost: high. Manual input forwarding, no Bevy picking, two renderer
  lifecycles, texture ownership handoff. Highest risk of stalling the project.

### C. Drop Bevy, return to raw wgpu — REJECTED

What M1–M13 did. Full control, but it re-implements what Bevy provides and
contradicts the explicit instruction to use Bevy for 3D.

## Decisions

### D1. Crate layout

```
engineer/
├── apps/engineer-desktop/   # binary: wires Bevy + bevy_egui, owns AppState
├── crates/engineer-core/    # domain + tokens. No bevy, no egui.
├── crates/engineer-scene/   # Bevy plugin: camera rig, grid, axes, robot spawn
├── crates/engineer-ui/      # egui panels, theme application, widgets
├── examples/robots/         # URDF sample models
└── docs/
```

`engineer-scene` depends on `engineer-core` (reads the robot model) and on
Bevy. `engineer-ui` depends on `engineer-core` and egui. Neither depends on
the other; `engineer-desktop` composes them.

### D2. Viewport as a texture

Concrete rules, because this is the riskiest component in M14:

- **Two cameras.** A window camera carries `PrimaryEguiContext` (egui draws to
  the window). The viewport camera renders to the image and must *not* carry
  it, otherwise egui draws into the viewport texture and feedback-loops.
- **Image format** `Bgra8UnormSrgb`, usage
  `RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_DST`.
- **DPI.** The image is sized in *physical* pixels:
  `logical_size * pixels_per_point`, rounded, clamped to ≥ 1.
  `ImageRenderTarget.scale_factor` is set to `1.0` because the image is
  already in physical pixels.
- **Resize lifecycle.** On size change: `remove_image(old_id)` from
  `EguiUserTextures`, then `add_image(EguiTextureHandle::Strong(handle))` on
  the new image. Never leak an id. Recreate only when the rounded physical
  size changes.
- **MSAA.** `Msaa::Off` set explicitly on the viewport camera (`Camera3d`
  defaults to 4×).
- **Input.** The camera controller reads the egui `Response` from the viewport
  image (drag delta, scroll delta) rather than Bevy's raw input, because egui
  consumes pointer events over the image. Keyboard shortcuts stay on egui.
- **Picking is not free.** Bevy picking needs pointer events that egui has
  already consumed. Selection (M15) ray-casts from the egui pointer through
  `Camera::viewport_to_world`. Recorded now so M15 does not assume otherwise.
- Fallback if the image target proves unstable: render to the window and let
  egui overlay the panels (`split_screen` pattern). This is a fallback, not a
  parallel path — we pick one and delete the other.

### D3. Domain model is renderer-agnostic

`engineer-core` exposes:

- `Project { name, robots, objects, appearance }`
- `Robot { name, links, joints, root }`
- `Link { name, visual, collision, inertial, parent_joint }`
- `Joint { name, kind, axis, origin, limits, parent, child, value }`
- `fk::compute(&Robot) -> HashMap<LinkId, Isometry3>` — pure, testable
- `urdf::import(bytes, base_dir) -> Result<Robot, ImportError>`
- `theme::{ThemeTokens, ThemeMode, Accent}` — tokens as plain data

Bevy converts the FK result into transforms each frame. It never reads URDF.

### D4. Theme tokens

Semantic tokens exactly as listed in `note.md` §3.2 (`background_primary`,
`surface`, `border`, `text_primary`, `accent`, `selection`, `focus`,
`warning`, `error`, `success`, …). `engineer-core` owns the token struct and
the contrast maths; `engineer-ui` maps tokens onto `egui::Visuals` and widget
states. Widgets request tokens; they never construct colors.

Accent handling: derive `accent_hover` / `accent_active` / `on_accent` by
lightening/darkening in linear space, then verify WCAG contrast. If contrast
fails, choose the nearest passing variant and surface a warning in Settings.
Never block the user's choice.

### D5. Layout

Persistent shell: menu bar, left Scene Explorer, centre viewport, right
Properties, bottom Console/Timeline, status bar. Panels are resizable and
collapsible; the default layout is restorable from View → Reset Layout.

**Mechanism:** plain egui `SidePanel` / `TopBottomPanel` / `CentralPanel`.
Not `egui_dock` — it would pin us to an older egui and adds a second styling
surface we do not need. "Dockable" in `note.md` §6.1 is satisfied by
"configurable": resizable, collapsible, restorable.

**Persistence:** hand-rolled. bevy_egui 0.43 has no persistence feature. A
`LayoutState` (panel widths, collapsed flags, active tabs) is serde-serialized
to the platform config directory on exit and on change. Global, not per
project.

### D6. State ownership

`engineer-desktop` owns a single `AppState` struct (project, selection,
viewport settings, appearance, console log). Systems read it; egui panels
mutate it; Bevy systems read it. No hidden second copy of the project.

### D7. Appearance settings have an owner: M14

`note.md` §6.3 and acceptance criteria 17–23 are not optional polish; they get
a home now. M14 ships:

- `ThemeMode` (dark / light / system) with system detection from the OS.
- Accent color: hex entry + a small preset row + reset to default.
- Contrast validation with a visible warning (icon + text, never color alone).
- Settings window reached from the menu bar, with an Appearance section.
- Tokens persisted alongside layout state.

Deferred to M18 (new milestone, "UI completeness"): UI density, monochrome
intensity, viewport appearance sub-settings (grid contrast, overlay opacity,
outline strength), code-editor theme, project-level appearance overrides.
They are recorded here so they are not silently dropped.

### D8. Tokens reach Bevy through a resource

`engineer-scene` defines `SceneTheme` (clear color, grid color, axis colors,
selection color) and a system that applies it. `engineer-desktop` copies
values from `ThemeTokens` into `SceneTheme` whenever appearance changes. This
is the only theme plumbing between UI and renderer; `engineer-scene` does not
depend on `engineer-ui` or on egui.

### D9. Persistence is defined now, shipped in M15

`Project` and all its parts derive serde with a `schema_version` field, so the
format is stable from the first commit. M14 ships New / Open / Save for the
*project document* (an empty world round-trips). Robot import joins it in M15.
Native file dialogs come from `rfd`, as in the previous build.

## Milestones

- **M14 — Foundation.** Workspace, Bevy+egui shell, theme tokens, settings
  window (appearance), docked layout with persistence, viewport with
  grid/axes/orbit-pan-zoom/fit/ortho-persp/presets, empty project,
  save/load of an empty project, console wired to real app messages,
  status bar, tests, ADRs.
- **M15 — URDF + FK + joint control.** Import, hierarchy, properties,
  sliders, selection via ray-cast from the egui pointer.
- **M16 — Timeline.** Keyframes, playback, scrubbing.
- **M17 — IK + six-axis arm demo.**
- **M18 — UI completeness.** Density, monochrome intensity, viewport
  appearance sub-settings, editor theme, project-level appearance overrides.

Each milestone: builds clean, tests pass, commit, `docs/STATUS.md` updated.

## Spec amendments

`note.md` says "3D rendering: wgpu" (header and §4) and "a dedicated rendering
system based on wgpu" (§6). Bevy *is* wgpu, but the statement is now
inaccurate. `note.md` is amended in place to name Bevy, with a pointer to
ADR-0001. `note.md` §17's thirteen-crate layout is also superseded by D1; the
consolidation is recorded in ADR-0002. Everything else in `note.md` stands.

## Risks

| Risk | Mitigation |
|---|---|
| `RenderTarget::Image` + egui texture registration misbehaves | Proven bevy_egui example; fallback in D2 |
| bevy_egui pins an older egui | Accept it; we do not need newest egui features |
| Bevy compile times slow iteration | `dynamic_linking` feature in dev profile, `cargo check` in loop |
| Panel state and Bevy state drift | Single `AppState`, D6 |
| Accent contrast failures | Derivation + validation in core, tested |

## What is left to the builder

- Exact token values for dark/light (start from a neutral gray ramp).
- Icon set and icon rendering strategy.
- Whether the timeline is a separate panel or a tab in the bottom panel.
- Font choice (system default vs bundled); bundled is preferred for
  cross-platform consistency but adds ~1 MB.
- Cursor/selection visuals inside the viewport (outline vs tint).
