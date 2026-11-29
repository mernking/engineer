# ADR-0002 — Three-crate layout, renderer-agnostic core

Date: 2026-11-29
Status: Accepted

## Context

`note.md` §17 proposes thirteen crates (`engineer-project`, `engineer-world`,
`engineer-robot`, `engineer-kinematics`, `engineer-theme`, `engineer-renderer`,
…). That split is reasonable for a mature platform but premature for a rebuild
whose first milestone is a shell and a viewport.

## Decision

```
apps/engineer-desktop/   binary: wires Bevy + bevy_egui, owns AppState
crates/engineer-core/    domain + design tokens. No bevy, no egui.
crates/engineer-scene/   Bevy plugin: camera, grid, axes, robot spawn
crates/engineer-ui/      egui panels, theme application, widgets
```

`engineer-scene` and `engineer-ui` both depend on `engineer-core` and never on
each other. The desktop app composes them.

## Rationale

- One place for the domain model means one place to test FK and URDF.
- The dependency rule (`core` knows nothing about rendering or widgets) is the
  property that makes the CLI and MCP server possible later. Thirteen crates
  would not improve that property, only the ceremony around it.
- Crates split when they earn it — when a compile boundary or a real
  independent consumer appears. `engineer-kinematics` and `engineer-physics`
  will be extracted when physics lands.

## Consequences

- §17 of `note.md` is superseded for crate names; the directory layout for
  `sdk/`, `examples/`, `tests/` still applies.
- If a crate grows past ~3k lines or gains a second consumer, split it and
  supersede this ADR.
