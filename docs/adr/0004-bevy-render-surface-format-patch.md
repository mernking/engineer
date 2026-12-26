# ADR-0004 — Vendor-patch bevy_render surface format selection

Date: 2026-12-25
Status: Accepted

## Context

`bevy_egui` 0.43 hardcodes its render pipeline target to
`Rgba8UnormSrgb` (non-HDR path). The primary window surface must therefore
be `Rgba8UnormSrgb`.

Upstream Bevy 0.20 picks the *first* of {Rgba8UnormSrgb, Bgra8UnormSrgb}
in the driver's surface-format list. On Mesa llvmpipe under Xwayland the
list is BGRA-first, so the surface is BGRA, the egui pass fails wgpu
validation, and the application quits immediately on startup
("Render pipeline targets are incompatible with render pass"). The same
build launched fine in earlier sessions when the Xwayland visual order
happened to list RGBA first — driver caps order is not something we
control, and user hardware varies.

## Decision

Two vendor patches under `[patch.crates-io]`:

1. **`bevy_render`** (`vendor/bevy_render`): in
   `src/view/window/mod.rs::create_surface`, prefer `Rgba8UnormSrgb`
   wherever it appears in the caps list; fall back to BGRA only if RGBA
   is absent. Best effort for the common case.
2. **`bevy_egui`** (`vendor/bevy_egui`): derive the egui pipeline target
   format from the camera's actual render target via
   `NormalizedRenderTargetExt::get_texture_view_format` (in both
   `extract_egui_camera_view_system` and `queue_pipelines_system`),
   instead of hardcoding `Rgba8UnormSrgb`. This is the real fix:
   a probe on the dev machine shows llvmpipe/Xwayland exposes **only**
   `[Bgra8UnormSrgb, Bgra8Unorm]` — no RGBA8 surface exists there at all,
   so patch 1 alone cannot help.

Both patches are marked with `ADR-0004` comments at the change sites.

## Alternatives

- Force another adapter (HighPower preference / adapter name): only
  llvmpipe is usable on the dev machine; doesn't fix the general case.
- GL backend: wgpu GL surface formats differ, but Bevy's GL support is
  limited and would be a bigger risk than the patch.
- Wait for upstream: bevy_egui hardcoding RGBA is arguably the bug, but
  we cannot ship around it today.

## Consequences

- `vendor/bevy_render` and `vendor/bevy_egui` must be updated deliberately
  when Bevy is bumped; re-apply both patches and re-check this ADR at
  every Bevy upgrade.
- Remove the patches when either (a) bevy selects formats by preference
  rather than caps order, or (b) bevy_egui derives its pipeline format
  from the surface (patch 2 becomes unnecessary; patch 1 can go with it).
- The dev machine's target dir grows by one rebuilt crate chain; prune
  duplicate artifacts when disk pressure appears (see TASKS).
