# ADR-0004 — Attach the primary egui context explicitly

Date: 2026-12-25
Status: Accepted

## Context

After a rebuild, the application window rendered black (or quit with a
wgpu validation error: egui pipeline `Rgba8UnormSrgb` vs render pass
`Bgra8UnormSrgb`). Investigation went through two red herrings:

1. **Surface format.** This machine's llvmpipe/X11 surface caps are
   `[Bgra8UnormSrgb, Bgra8Unorm]` — no RGBA8 surface exists. Upstream
   Bevy picks the first sRGB caps format. But Bevy *normalizes* BGRA
   window formats to RGBA for its internal main texture
   (`normalize_bgra8` in `bevy_render::camera`), and bevy_egui's
   hardcoded RGBA pipeline targets that normalized texture. So the
   window surface format was never the problem. (Vendor patches for
   both crates were built during the investigation and removed once
   this was understood — they fought Bevy's normalization.)

2. **Context auto-attachment.** bevy_egui's
   `setup_primary_egui_context_system` attaches `PrimaryEguiContext`
   to the *first found* camera with `Added<Camera>`. With two cameras
   in different archetypes (window camera vs viewport camera),
   "first found" depends on archetype ordering — which flipped after
   unrelated code changes. The context landed on the viewport camera:
   egui drew into the viewport texture (format mismatch vs the RGBA
   pipeline → validation error; and a black window when formats
   happened to agree, because nothing draws egui to the window).

## Decision

Attach the context explicitly and deterministically:

- `spawn_scene_cameras` returns the window camera entity.
- The desktop inserts `(EguiContext::default(), PrimaryEguiContext)`
  on exactly that entity at startup.
- `EguiGlobalSettings.auto_create_primary_context = false` so the
  auto-attach system never runs.

## Consequences

- Camera/archetype changes can no longer silently move the UI to the
  wrong render target.
- No vendor patches remain; upstream Bevy/bevy_egui are used as-is.
- If a second egui context is ever needed (e.g. a floating viewport
  window), spawn it explicitly the same way — never rely on auto-create
  ordering with multiple cameras.
