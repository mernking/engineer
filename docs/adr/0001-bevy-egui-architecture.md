# ADR-0001 — Bevy for 3D, egui for the interface, Bevy owns the window

Date: 2026-11-29
Status: Accepted

## Context

Engineer needs a 3D engineering viewport (articulated robots, PBR materials,
lighting, grid, axes, later animation clips) and a dense, professional
interface (menu bar, scene tree, property grid, console, timeline).

The pre-reset build hand-wrote a wgpu renderer. It worked but every engine
feature — shadows, glTF, animation, gizmos — had to be written from scratch.

## Decision

1. Bevy renders all 3D.
2. egui renders all interface chrome, via `bevy_egui`.
3. Bevy owns the window and the event loop.
4. The viewport camera renders into an `Image`; egui displays that image in the
   central panel, so panels dock around a real 3D view rather than floating
   over it.

## Alternatives

- **eframe hosts, Bevy headless in a thread.** Rejected. Requires sharing a
  wgpu device across two renderer lifecycles, forwarding input by hand, and
  gives up Bevy's render-graph ownership. Highest risk of stalling.
- **Raw wgpu (previous build).** Rejected. Reimplements what Bevy provides and
  contradicts the product decision to use Bevy.

## Consequences

- Our egui version is pinned by `bevy_egui` (0.36 at time of writing), not by
  the newest egui release.
- Bevy picking cannot be used directly: egui consumes pointer events over the
  viewport image, so selection ray-casts from the egui pointer.
- Bevy compile times are the dominant build cost. `dynamic_linking` in the dev
  profile mitigates this; `cargo check` is the inner loop.
- `engineer-core` must stay free of Bevy types so the CLI and MCP server can
  use it headless later.
