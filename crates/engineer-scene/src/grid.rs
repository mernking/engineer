//! The engineering floor grid and the world axes.
//!
//! Drawn with gizmos rather than meshes: it is line work that changes with the
//! theme, needs no assets, and costs nothing to build.

use bevy::prelude::*;

use crate::camera::WORLD_UP;
use crate::theme::{SceneTheme, ViewportSettings};

/// Length of each axis arm, in metres.
pub const AXIS_LENGTH: f32 = 2.0;

/// Scale a color's alpha, clamped to a valid range.
fn scaled_alpha(color: Color, scale: f32) -> Color {
    color.with_alpha((color.alpha() * scale).clamp(0.0, 1.0))
}

pub fn draw_grid(
    mut gizmos: Gizmos,
    theme: Res<SceneTheme>,
    settings: Res<ViewportSettings>,
) {
    if !settings.grid_visible {
        return;
    }
    let extent = settings.grid_extent as i32;
    let step = 1.0f32;
    let major_every = settings.grid_major_every.max(1) as i32;
    let span = extent as f32 * step;

    for i in -extent..=extent {
        if i == 0 {
            // The centre lines belong to the axes, not the grid.
            continue;
        }
        let offset = i as f32 * step;
        let color = scaled_alpha(
            if i % major_every == 0 {
                theme.grid_major
            } else {
                theme.grid_minor
            },
            settings.grid_alpha_scale,
        );

        // Lines parallel to X.
        gizmos.line(
            Vec3::new(-span, offset, 0.0),
            Vec3::new(span, offset, 0.0),
            color,
        );
        // Lines parallel to Y.
        gizmos.line(
            Vec3::new(offset, -span, 0.0),
            Vec3::new(offset, span, 0.0),
            color,
        );
    }

    // Outer boundary, so the floor has an edge rather than fading out.
    let edge = scaled_alpha(theme.grid_major, settings.grid_alpha_scale);
    gizmos.line(Vec3::new(-span, -span, 0.0), Vec3::new(span, -span, 0.0), edge);
    gizmos.line(Vec3::new(span, -span, 0.0), Vec3::new(span, span, 0.0), edge);
    gizmos.line(Vec3::new(span, span, 0.0), Vec3::new(-span, span, 0.0), edge);
    gizmos.line(Vec3::new(-span, span, 0.0), Vec3::new(-span, -span, 0.0), edge);
}

pub fn draw_axes(mut gizmos: Gizmos, theme: Res<SceneTheme>, settings: Res<ViewportSettings>) {
    if !settings.axes_visible {
        return;
    }
    let o = Vec3::ZERO;
    gizmos.line(o, Vec3::X * AXIS_LENGTH, theme.axis_x);
    gizmos.line(o, Vec3::Y * AXIS_LENGTH, theme.axis_y);
    gizmos.line(o, WORLD_UP * AXIS_LENGTH, theme.axis_z);
}
