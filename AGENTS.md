# AGENTS.md — working on Engineer

Start here. This file is the entry point; everything else is reached
through the pointers below, loaded only when the task needs it.

## Where things stand (read first, every session)

1. `docs/STATUS.md` — current milestone and state. **Done when:** you can
   name the active milestone and its next unchecked task.
2. `docs/TASKS.md` — task tracker. Work top-down within the active
   milestone; check boxes off as you finish them.
3. `docs/ROADMAP.md` — the post-M18 plan (AI agent, MuJoCo/Chrono,
   firmware lockstep, multi-physics). Reach for it when a task touches
   anything beyond the current milestone.
4. `docs/note.md` — the product specification (vision, rules 1–16).
   Reach for it when a design choice is unclear.
5. `docs/adr/` — architecture decisions. Read the ones touching your
   files before changing them; add a new ADR for new irreversible
   choices (next number, `docs/adr/NNNN-title.md`).

## The shape of the work

```
crates/engineer-core    domain + tokens. NO bevy, NO egui, NO physics deps.
crates/engineer-scene   Bevy viewport (camera, grid, robots, picking).
crates/engineer-ui      egui shell/panels/theme. NO bevy.
apps/engineer-desktop   composition root: AppState, bridge, file flows.
```

Leading words for this codebase: **tokens** (widgets request semantic
colors, never invent one), **motor** (every movable joint is one uniform
actuator surface — sliders, SDK, agent, and future physics backends all
drive joints through it), **domains** (each physics engine is an
optional, individually switchable module behind the core trait).

## Rules that bite (learned the hard way)

- **Attach the egui context explicitly.** `spawn_scene_cameras` returns
  the window camera; the desktop inserts `(EguiContext, PrimaryEguiContext)`
  there and sets `auto_create_primary_context = false`. Auto-attach picks
  the first-found camera by archetype order and flipped to the viewport
  camera once already — black window, zero errors. (ADR-0004.)
- **Colors come from tokens.** `engineer-core::ThemeTokens` → `apply_theme`.
  A literal `Color32` in a panel is a bug review will bounce.
- **Status never rides on color alone** — icon + text, always.
- **Textures off by default.** Links render flat grayscale; URDF colors
  apply only when the user enables textured materials in Settings.
- **The write destination for appearance follows the final override
  checkbox**, not the snapshot from dialog-open (`store_appearance_from_model`).
- **Selection stroke is text color** for selected labels in egui — never
  `Stroke::NONE` there (invisible text regression, tested).
- **Fonts lack many glyphs** (→, ⚠, ● rendered as boxes). Use ASCII/text
  equivalents; paint icons with the painter instead (folder/chevron).
- **Builds are slow and the disk fills.** Bevy test-profile builds take
  minutes on this 4-core box; run builds in the background, never
  `cargo clean` casually, and run `python3 scripts/prune_target.py` when
  linking fails with bus errors (disk 100%).

## Commands

```bash
cargo run -p engineer-desktop     # the app (Linux first)
cargo test --workspace            # full suite (~125 tests)
cargo test -p engineer-core       # fast inner loop for domain logic
cargo check -p engineer-ui --tests
```

Completion criterion for any change: workspace tests green, zero
warnings, app smoke-runs (stays alive, no `ERROR` lines) when the
change touches rendering/UI.

## Commit discipline

- One coherent step per commit; message says what and why.
- Update `docs/TASKS.md` checkboxes in the same commit as the work.
- Update `docs/STATUS.md` + `docs/MILESTONES.md` when a milestone closes.
- Never leave the tree uncommitted between sessions — restarts happen.

## Before you call it done

1. Tests green, zero warnings (`grep -c "^warning"` on the test log = 0).
2. Screenshot the app when UI changed (`xwininfo` + `import -window`;
   there is no xdotool here — drive interactions by state, not clicks).
3. Tasks/docs updated in the same commit.
