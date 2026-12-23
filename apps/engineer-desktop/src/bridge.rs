//! The viewport bridge: connects the Bevy viewport camera to an egui texture.
//!
//! One `ViewportTarget` (in `engineer-scene`) owns the image. This module
//! creates it, registers its handle with egui exactly once, and resizes it in
//! place to match the central panel. Because the handle never changes, the
//! camera target and the egui texture stay valid across resizes — no
//! re-registration, no leaked texture ids.

use bevy::prelude::*;
use bevy_egui::{EguiTextureHandle, EguiUserTextures};

use engineer_scene::ViewportTarget;

/// Initial viewport size (physical pixels) before the first panel measure.
pub const INITIAL_SIZE: UVec2 = UVec2::new(1280, 720);

/// Create the viewport target and register it with egui (once).
pub fn init_viewport_image(
    mut commands: Commands,
    mut images: ResMut<Assets<bevy::image::Image>>,
    mut egui_textures: ResMut<EguiUserTextures>,
) {
    let target = ViewportTarget::new(&mut images, INITIAL_SIZE);
    if let Some(handle) = target.image() {
        egui_textures.add_image(EguiTextureHandle::Strong(handle.clone()));
    }
    commands.insert_resource(target);
}

/// Convert a logical panel size to the physical pixels the image needs.
pub fn physical_size(logical: bevy::math::Vec2, pixels_per_point: f32) -> UVec2 {
    let ppp = if pixels_per_point > 0.0 { pixels_per_point } else { 1.0 };
    UVec2::new(
        (logical.x * ppp).round().max(1.0) as u32,
        (logical.y * ppp).round().max(1.0) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_size_is_scaled_by_pixels_per_point() {
        assert_eq!(physical_size(Vec2::new(800.0, 600.0), 1.0), UVec2::new(800, 600));
        assert_eq!(physical_size(Vec2::new(800.0, 600.0), 2.0), UVec2::new(1600, 1200));
        assert_eq!(physical_size(Vec2::new(800.0, 600.0), 1.5), UVec2::new(1200, 900));
    }

    #[test]
    fn a_collapsed_panel_never_requests_a_zero_texture() {
        assert_eq!(physical_size(Vec2::ZERO, 2.0), UVec2::new(1, 1));
        assert_eq!(physical_size(Vec2::new(-5.0, -1.0), 1.0), UVec2::new(1, 1));
    }

    #[test]
    fn a_bad_scale_factor_falls_back_to_one() {
        assert_eq!(physical_size(Vec2::new(100.0, 50.0), 0.0), UVec2::new(100, 50));
    }
}
