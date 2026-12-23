# ADR-0003 — Viewport Texture Bridge

Date: 2026-11-29
Status: Accepted

## Context

The desktop application needs to display a Bevy-rendered 3D viewport inside an
egui panel. Bevy owns the window and event loop; egui draws via `bevy_egui`.
The 3D camera must render into a texture that egui can display.

## Decision

We use a two-camera setup with a render-to-image approach:

1. **Window Camera** — carries `PrimaryEguiContext`, renders nothing 3D, only
   serves as the egui draw target. Order 1.
2. **Viewport Camera** — renders the 3D scene into an `Image` resource.
   Order 0. Must *not* carry `PrimaryEguiContext` (otherwise egui would draw
   into the viewport texture and create a feedback loop).

The viewport image format is `Bgra8UnormSrgb` with usages
`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_DST`. Sized in *physical pixels*
(logical × pixels_per_point). `ImageRenderTarget.scale_factor = 1.0` because
the image is already in physical pixels.

On resize: the image is resized **in place** (`Image::resize` on the existing
asset). The handle never changes, so the camera's render target and the egui
texture registration (done once, `EguiTextureHandle::Strong`) stay valid and
no texture IDs can leak. This supersedes the original recreate-and-re-register
approach, which needed camera retargeting on every panel resize.

MSAA is explicitly disabled on the viewport camera (`Msaa::Off`) because
`Camera3d` defaults to 4× which kills performance on integrated graphics.

Input for the camera controller comes from the egui `Response` of the viewport
image widget (drag delta, scroll delta), not Bevy raw input, because egui
consumes pointer events over the image.

Picking is *not* free: Bevy's picking needs pointer events that egui has
already consumed. Selection (M15) will ray-cast from the egui pointer through
`Camera::viewport_to_world`.

Fallback if the image target proves unstable: render 3D to the window and let
egui overlay panels (`split_screen` pattern). This is a fallback, not a
parallel path — we pick one and delete the other.

## Consequences

- The viewport bridge is the highest-risk component in M14.
- `engineer-desktop` owns the bridge logic; `engineer-scene` provides the
  `ViewportTarget` resource and camera; `engineer-ui` displays the texture in
  the central panel.
- Physical pixel sizing ensures crisp rendering on HiDPI displays.
- In-place resize keeps one handle for camera target + egui texture; tested.