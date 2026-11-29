# M14 — Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A desktop application that opens a window, shows a Bevy-rendered 3D viewport inside an egui shell, with a themed monochrome interface, appearance settings, and a saveable empty project.

**Architecture:** Bevy owns the window and event loop. `bevy_egui` draws the shell. The viewport camera renders into an `Image`, registered as an egui texture and drawn in the central panel. `engineer-core` holds the domain model and design tokens with no renderer or widget dependency.

**Tech Stack:** Rust 1.99, edition 2024, bevy 0.20, bevy_egui 0.43 (egui 0.36), serde, rfd.

**Spec:** `docs/superpowers/specs/2026-11-29-engineer-rebuild-design.md`

## Global Constraints

- `engineer-core` must not depend on `bevy*` or `egui*`.
- Bevy built with `default-features = false`; no `bevy_gilrs`, no `bevy_audio`
  (this machine has no `libudev`/`libasound`).
- Viewport image: `Bgra8UnormSrgb`, `RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_DST`.
- Viewport image sized in physical pixels; `scale_factor = 1.0`.
- `Msaa::Off` on the viewport camera.
- Accent color must pass WCAG AA (4.5:1) for text on surface; derive a passing
  variant rather than rejecting the user's choice.
- Status and validation states use icon + text, never color alone.
- Every task ends with a commit.

## Review Focus

- **First launch on a machine with no GPU driver beyond Vulkan 1.2.** Expected:
  the app opens or prints one actionable error line, never a silent blank window.
- **Window resize while the viewport is docked.** Expected: viewport follows
  the panel, no stretched or clipped image, no texture leak.
- **HiDPI (2×) display.** Expected: viewport is sharp, panels are not double-scaled.
- **Accent set to near-black or near-white.** Expected: readable text; a
  warning is shown, and the choice is still applied.
- **Panel widths dragged to extremes.** Expected: viewport never collapses to
  zero or overlaps panels; layout restores after restart.

---

### Task 1: Workspace skeleton

**Files:**
- Create: `Cargo.toml`, `crates/engineer-core/Cargo.toml`, `crates/engineer-core/src/lib.rs`, `crates/engineer-scene/Cargo.toml`, `crates/engineer-scene/src/lib.rs`, `crates/engineer-ui/Cargo.toml`, `crates/engineer-ui/src/lib.rs`, `apps/engineer-desktop/Cargo.toml`, `apps/engineer-desktop/src/main.rs`

**Interfaces:**
- Produces: workspace members; `engineer_core`, `engineer_scene`, `engineer_ui` crates; binary `engineer-desktop`.

- [ ] **Step 1:** Create the workspace manifest with `resolver = "3"`, shared `[workspace.package]` (version `0.1.0`, edition `2024`), and `[workspace.dependencies]` for bevy, bevy_egui, egui, serde, serde_json, rfd.
- [ ] **Step 2:** Create four member crates, each with an empty `lib.rs` / `main.rs`.
- [ ] **Step 3:** Run `cargo check --workspace`. Expected: PASS, no dependencies compiled yet.
- [ ] **Step 4:** Commit `chore: workspace skeleton`.

### Task 2: Core color maths

**Files:**
- Create: `crates/engineer-core/src/color.rs`
- Test: same file, `#[cfg(test)]`

**Interfaces:**
- Produces: `Rgba { r: u8, g: u8, b: u8, a: u8 }`, `Rgba::from_hex(&str) -> Result<Rgba, HexError>`, `Rgba::to_hex(self) -> String`, `Rgba::relative_luminance(self) -> f32`, `contrast_ratio(a: Rgba, b: Rgba) -> f32`, `Rgba::lighten(self, amount: f32) -> Rgba`, `Rgba::darken(self, amount: f32) -> Rgba`, `best_text_on(bg: Rgba, candidates: &[Rgba]) -> Rgba`.

- [ ] **Step 1:** Write failing tests: `#3b82f6` parses and round-trips; `#fff` rejected (needs 6 digits); black/white contrast is 21.0; `best_text_on` picks the higher-contrast candidate; lighten of mid-gray is lighter than input.
- [ ] **Step 2:** Run `cargo test -p engineer-core`. Expected: FAIL (no items).
- [ ] **Step 3:** Implement using the WCAG relative-luminance formula (sRGB → linear via the 0.03928 knee, then `0.2126R + 0.7152G + 0.0722B`).
- [ ] **Step 4:** Run `cargo test -p engineer-core`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): color maths with WCAG contrast`.

### Task 3: Design tokens

**Files:**
- Create: `crates/engineer-core/src/theme.rs`
- Modify: `crates/engineer-core/src/lib.rs`

**Interfaces:**
- Produces: `ThemeMode { Dark, Light, System }`, `Accent { hex: String }` (default `#3B82F6`), `ThemeTokens` with fields `background_primary, background_secondary, surface, surface_elevated, border, border_strong, text_primary, text_secondary, text_muted, accent, accent_hover, accent_active, on_accent, selection, focus, warning, error, success` (all `Rgba`), plus `ThemeTokens::for_mode(mode: ThemeMode, accent: Rgba) -> ThemeTokens`, `ThemeTokens::accent_warning(&self) -> Option<String>`, and `ThemeTokens::resolve_mode(mode, system_prefers_dark: bool) -> ThemeMode`.

- [ ] **Step 1:** Write failing tests: dark tokens have luminance < 0.1 for `background_primary` and > 0.5 for `text_primary`; light mode is the inverse; `on_accent` has ≥ 4.5:1 against `accent` for the default accent; a near-white accent produces `Some` warning; `resolve_mode(System, false)` yields `Light`.
- [ ] **Step 2:** Run `cargo test -p engineer-core`. Expected: FAIL.
- [ ] **Step 3:** Implement a neutral gray ramp (11 steps) and derive accent variants by lightening/darkening until contrast passes, capped at 8 iterations.
- [ ] **Step 4:** Run `cargo test -p engineer-core`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): semantic theme tokens`.

### Task 4: Project model

**Files:**
- Create: `crates/engineer-core/src/project.rs`
- Modify: `crates/engineer-core/src/lib.rs`

**Interfaces:**
- Produces: `Project { schema_version: u32, name: String, robots: Vec<Robot>, objects: Vec<WorldObject>, appearance: Appearance }`; `Project::new_empty(name) -> Project`; `Project::to_json(&self) -> Result<String, serde_json::Error>`; `Project::from_json(&str) -> Result<Project, ProjectError>`; `Appearance { mode: ThemeMode, accent_hex: String }`; `SCHEMA_VERSION: u32 = 1`.

- [ ] **Step 1:** Write failing tests: empty project round-trips through JSON; `schema_version` is 1; a JSON blob with `schema_version: 2` returns `ProjectError::UnsupportedVersion(2)`; malformed JSON returns `ProjectError::Parse`.
- [ ] **Step 2:** Run `cargo test -p engineer-core`. Expected: FAIL.
- [ ] **Step 3:** Implement with serde derive and a manual version gate before deserializing the body.
- [ ] **Step 4:** Run `cargo test -p engineer-core`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): versioned project document`.

### Task 5: Bevy scene plugin

**Files:**
- Create: `crates/engineer-scene/src/lib.rs`, `crates/engineer-scene/src/camera.rs`, `crates/engineer-scene/src/grid.rs`, `crates/engineer-scene/src/theme.rs`

**Interfaces:**
- Produces: `ScenePlugin`; `OrbitCamera { target: Vec3, yaw: f32, pitch: f32, distance: f32, projection: Projection }` with `Projection { Perspective, Orthographic }`; `OrbitCamera::apply(&self, transform: &mut Transform, camera: &mut Projection)`; `CameraPreset { Isometric, Top, Front, Right }`; `SceneTheme { background: Color, grid_minor: Color, grid_major: Color, axis_x/y/z: Color }`; `ViewportTarget` resource holding `Handle<Image>` and current physical size.

- [ ] **Step 1:** Write a failing test: `OrbitCamera` at yaw 0 / pitch 0 / distance 10 looks from `+Z` at the origin; `CameraPreset::Top` yields pitch clamped to ±89°; `apply` never produces NaN for any preset.
- [ ] **Step 2:** Run `cargo test -p engineer-scene`. Expected: FAIL.
- [ ] **Step 3:** Implement the camera, grid gizmos (1 m minor, 10 m major), RGB axes, and a `sync_scene_theme` system reading `SceneTheme`.
- [ ] **Step 4:** Run `cargo test -p engineer-scene`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(scene): camera rig, grid, axes, scene theme`.

### Task 6: UI theme application

**Files:**
- Create: `crates/engineer-ui/src/lib.rs`, `crates/engineer-ui/src/theme.rs`
- Test: `crates/engineer-ui/src/theme.rs`

**Interfaces:**
- Produces: `apply_theme(ctx: &egui::Context, tokens: &ThemeTokens)`; `to_color32(c: Rgba) -> egui::Color32`; `WidgetStates` mapping covered by `apply_theme`.

- [ ] **Step 1:** Write a failing test: `to_color32` maps `#3b82f6` to `Color32::from_rgb(0x3b, 0x82, 0xf6)`; after `apply_theme`, `ctx.style().visuals.panel_fill` equals `tokens.background_secondary`.
- [ ] **Step 2:** Run `cargo test -p engineer-ui`. Expected: FAIL.
- [ ] **Step 3:** Implement a full `Visuals` mapping: panel fill, window fill, faint bg, extreme bg, widget bg (inactive/hovered/active/open), stroke, selection, hyperlink, warn/error colors, text colors, corner radius 4, window shadow off.
- [ ] **Step 4:** Run `cargo test -p engineer-ui`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(ui): egui theme application from tokens`.

### Task 7: Application shell

**Files:**
- Create: `crates/engineer-ui/src/shell.rs`, `crates/engineer-ui/src/layout.rs`, `crates/engineer-ui/src/panels/explorer.rs`, `.../properties.rs`, `.../console.rs`, `.../settings.rs`
- Modify: `crates/engineer-ui/src/lib.rs`

**Interfaces:**
- Consumes: `ThemeTokens`, `Project`.
- Produces: `LayoutState { left_width, right_width, bottom_height, left_open, right_open, bottom_open }` (serde, `Default`); `ShellOutput { menu: MenuAction, settings_open: bool }`; `MenuAction { New, Open, Save, SaveAs, Quit, ResetLayout, LoadSample, ToggleTheme, OpenSettings }`; `draw_shell(ctx, &mut UiState, &Project, &ThemeTokens) -> ShellOutput`.

- [ ] **Step 1:** Write a failing test: `LayoutState::default()` clamps widths to sane bounds; `LayoutState` round-trips through JSON.
- [ ] **Step 2:** Run `cargo test -p engineer-ui`. Expected: FAIL.
- [ ] **Step 3:** Implement the menu bar, resizable left/right/bottom panels, status bar, and the Settings window with mode selector, accent hex field, preset swatches, contrast warning, and reset.
- [ ] **Step 4:** Run `cargo test -p engineer-ui`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(ui): application shell and settings window`.

### Task 8: Desktop app and viewport bridge

**Files:**
- Create: `apps/engineer-desktop/src/main.rs`, `src/app.rs`, `src/bridge.rs`, `src/persist.rs`

**Interfaces:**
- Consumes: everything above.
- Produces: `AppState { project, project_path, dirty, tokens, layout, console: Vec<LogLine>, selection: Option<Selection>, settings_open }`; `ViewportBridge { image: Handle<Image>, size: UVec2 }` with `ensure_size(&mut Assets<Image>, &mut EguiUserTextures, UVec2) -> Handle<Image>`.

- [ ] **Step 1:** Write a failing test: `ViewportBridge::ensure_size` reuses the handle when the size is unchanged and returns a new handle when it changes.
- [ ] **Step 2:** Run `cargo test -p engineer-desktop`. Expected: FAIL.
- [ ] **Step 3:** Implement the Bevy app: window camera with `PrimaryEguiContext`, viewport camera targeting the image, `Msaa::Off`, egui shell system in `EguiPrimaryContextPass`, camera input from the egui `Response`, save/load through `rfd`, layout persistence in the config dir.
- [ ] **Step 4:** Run `cargo run -p engineer-desktop`. Expected: window opens, grid and axes visible, panels respond, theme toggle works.
- [ ] **Step 5:** Commit `feat(desktop): Bevy viewport inside egui shell`.

### Task 9: Documentation

**Files:**
- Modify: `docs/STATUS.md`, `docs/MILESTONES.md`
- Create: `docs/adr/0003-viewport-texture-bridge.md`

- [ ] **Step 1:** Record the bridge design and the two-camera rule in ADR-0003.
- [ ] **Step 2:** Mark M14 done in `MILESTONES.md`, update `STATUS.md`.
- [ ] **Step 3:** Commit `docs: M14 complete`.
