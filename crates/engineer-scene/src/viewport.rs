//! The render target the viewport camera draws into.
//!
//! The image is sized in physical pixels. The desktop layer registers its
//! handle with egui and re-registers whenever [`ViewportTarget::ensure_size`]
//! reports that a new handle was created.

use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};

/// Format egui can sample directly.
pub const VIEWPORT_FORMAT: TextureFormat = TextureFormat::Bgra8UnormSrgb;

#[derive(Resource, Clone, Debug, Default)]
pub struct ViewportTarget {
    image: Option<Handle<Image>>,
    size: UVec2,
}

impl ViewportTarget {
    pub fn new(images: &mut Assets<Image>, size: UVec2) -> Self {
        let size = clamp_size(size);
        Self {
            image: Some(create_image(images, size)),
            size,
        }
    }

    pub fn image(&self) -> Option<&Handle<Image>> {
        self.image.as_ref()
    }

    pub fn size(&self) -> UVec2 {
        self.size
    }

    pub fn aspect(&self) -> f32 {
        self.size.x.max(1) as f32 / self.size.y.max(1) as f32
    }

    /// Resize if needed. Returns `true` when a new image was created, which
    /// means the caller must drop the old egui texture id and register the
    /// new handle.
    pub fn ensure_size(&mut self, images: &mut Assets<Image>, size: UVec2) -> bool {
        let size = clamp_size(size);
        if size == self.size {
            return false;
        }
        self.size = size;
        self.image = Some(create_image(images, size));
        true
    }
}

/// A zero-sized render target is invalid; the panel can be dragged to nothing.
fn clamp_size(size: UVec2) -> UVec2 {
    UVec2::new(size.x.max(1), size.y.max(1))
}

fn create_image(images: &mut Assets<Image>, size: UVec2) -> Handle<Image> {
    let extent = Extent3d {
        width: size.x,
        height: size.y,
        depth_or_array_layers: 1,
    };
    let mut image = Image {
        texture_descriptor: TextureDescriptor {
            label: Some("engineer-viewport"),
            size: extent,
            dimension: TextureDimension::D2,
            format: VIEWPORT_FORMAT,
            mip_level_count: 1,
            sample_count: 1,
            usage: TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_DST
                | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        },
        ..default()
    };
    image.resize(extent);
    images.add(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Assets<Image> {
        Assets::<Image>::default()
    }

    #[test]
    fn an_unchanged_size_keeps_the_handle() {
        let mut images = assets();
        let mut target = ViewportTarget::new(&mut images, UVec2::new(640, 480));
        let handle = target.image().cloned().unwrap();
        let recreated = target.ensure_size(&mut images, UVec2::new(640, 480));
        assert!(!recreated);
        assert_eq!(*target.image().unwrap(), handle);
    }

    #[test]
    fn a_changed_size_creates_a_new_handle() {
        let mut images = assets();
        let mut target = ViewportTarget::new(&mut images, UVec2::new(640, 480));
        let handle = target.image().cloned().unwrap();
        let recreated = target.ensure_size(&mut images, UVec2::new(800, 600));
        assert!(recreated);
        assert_ne!(*target.image().unwrap(), handle);
        assert_eq!(target.size(), UVec2::new(800, 600));
    }

    #[test]
    fn a_collapsed_panel_does_not_produce_a_zero_sized_texture() {
        let mut images = assets();
        let target = ViewportTarget::new(&mut images, UVec2::new(0, 0));
        assert_eq!(target.size(), UVec2::new(1, 1));
    }

    #[test]
    fn aspect_is_width_over_height() {
        let mut images = assets();
        let target = ViewportTarget::new(&mut images, UVec2::new(1600, 800));
        assert!((target.aspect() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_image_has_the_format_egui_expects() {
        let mut images = assets();
        let target = ViewportTarget::new(&mut images, UVec2::new(64, 64));
        let image = images.get(target.image().unwrap()).expect("image exists");
        assert_eq!(image.texture_descriptor.format, VIEWPORT_FORMAT);
    }
}
