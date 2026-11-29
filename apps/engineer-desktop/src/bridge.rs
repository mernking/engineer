//! The viewport bridge: connects the Bevy viewport camera to an egui texture.

use bevy::ecs::system::SystemParam;
use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};
use bevy_egui::{EguiContexts, EguiTextureHandle, EguiUserTextures};

use engineer_scene::viewport::{ViewportTarget, VIEWPORT_FORMAT};

/// Format egui can sample directly.
const VIEWPORT_IMAGE_FORMAT: TextureFormat = VIEWPORT_FORMAT;

/// System parameter for managing the viewport texture.
#[derive(SystemParam)]
pub struct ViewportBridge<'w, 's> {
    images: ResMut<'w, Assets<Image>>,
    egui_textures: ResMut<'w, EguiUserTextures>,
    contexts: EguiContexts<'w, 's>,
    viewport_target: ResMut<'w, ViewportTarget>,
}

impl ViewportBridge<'_, '_> {
    /// Ensure the viewport texture exists and is registered with egui.
    ///
    /// Returns the egui texture ID for the viewport image.
    pub fn prepare(&mut self, size: UVec2) -> egui::TextureId {
        // Resize the viewport image if needed
        let recreated = self.viewport_target.ensure_size(&mut self.images, size);
        
        // Get the image handle
        let image_handle = self.viewport_target.image().cloned();
        
        let texture_id = if let Some(handle) = image_handle {
            if recreated {
                self.egui_textures.add_image(EguiTextureHandle::Strong(handle))
            } else {
                self.egui_textures.add_image(EguiTextureHandle::Strong(handle))
            }
        } else {
            // Create a minimal 1x1 image if none exists
            let handle = create_viewport_image(&mut self.images, UVec2::new(1, 1));
            self.egui_textures.add_image(EguiTextureHandle::Strong(handle))
        };
        
        texture_id
    }
}

/// Create a new viewport image with the given size.
pub fn create_viewport_image(images: &mut Assets<Image>, size: UVec2) -> Handle<Image> {
    let size = clamp_size(size);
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
            format: VIEWPORT_IMAGE_FORMAT,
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

/// Clamp size to minimum 1x1.
fn clamp_size(size: UVec2) -> UVec2 {
    UVec2::new(size.x.max(1), size.y.max(1))
}