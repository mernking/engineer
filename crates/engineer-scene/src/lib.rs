//! The Bevy side of Engineer: the viewport camera, the floor grid, the world
//! axes, and the theme the scene draws with.
//!
//! Nothing here knows about egui. The desktop application owns the window and
//! the interface; this crate only owns what happens inside the 3D view.

pub mod camera;
pub mod grid;
pub mod robot;
pub mod theme;
pub mod viewport;

use bevy::prelude::*;
use bevy::camera::RenderTarget;

pub use camera::{CameraPreset, OrbitCamera, ProjectionMode, WORLD_UP};
pub use robot::{
    IkTarget, JointValues, LinkMaterials, LinkNode, RobotScenePlugin, SceneRobots,
    SceneSelection, robot_offsets, scene_bounds,
};
pub use theme::{SceneTheme, ViewportSettings, to_color};
pub use viewport::ViewportTarget;

/// Marks the camera that renders into the viewport image.
#[derive(Component)]
pub struct ViewportCamera;

/// Marks the camera that renders the window and carries the egui context.
#[derive(Component)]
pub struct WindowCamera;

/// Marks the key light, so its direction can be tied to the camera later.
#[derive(Component)]
pub struct KeyLight;

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneTheme>()
            .init_resource::<ViewportSettings>()
            .add_plugins(RobotScenePlugin)
            .add_systems(Update, (sync_camera, sync_shadows, grid::draw_grid, grid::draw_axes));
    }
}

/// Toggle key-light shadows from the rendering-quality setting.
pub fn sync_shadows(
    settings: Res<ViewportSettings>,
    mut lights: Query<&mut DirectionalLight, With<KeyLight>>,
) {
    for mut light in &mut lights {
        if light.shadow_maps_enabled != settings.shadows_enabled {
            light.shadow_maps_enabled = settings.shadows_enabled;
        }
    }
}

/// Push the orbit camera's state onto the Bevy camera components.
pub fn sync_camera(
    target: Option<Res<ViewportTarget>>,
    mut cameras: Query<(&OrbitCamera, &mut Transform, &mut Projection), With<ViewportCamera>>,
) {
    let aspect = target.map(|t| t.aspect()).unwrap_or(16.0 / 9.0);
    for (orbit, mut transform, mut projection) in &mut cameras {
        *transform = orbit.transform();
        let wanted = orbit.projection_for(aspect);
        // Writing every frame would mark the projection changed and rebuild
        // the frustum each time; only write when it actually differs.
        if std::mem::discriminant(&*projection) != std::mem::discriminant(&wanted) {
            *projection = wanted;
        } else {
            match (&mut *projection, wanted) {
                (Projection::Perspective(current), Projection::Perspective(next)) => {
                    if current.fov != next.fov || current.aspect_ratio != next.aspect_ratio {
                        *current = next;
                    }
                }
                (Projection::Orthographic(current), Projection::Orthographic(next)) => {
                    if current.scale != next.scale {
                        *current = next;
                    }
                }
                _ => {}
            }
        }
    }
}

/// Spawn the two cameras and a light. Called once from the desktop startup.
/// Returns the window camera entity (the egui host).
pub fn spawn_scene_cameras(
    commands: &mut Commands,
    viewport_image: Handle<Image>,
) -> Entity {
    // The window camera exists so egui has something to draw on. It sees no
    // 3D geometry: the viewport camera draws all of it into the texture.
    let window_camera = commands.spawn((
        WindowCamera,
        Camera3d::default(),
        Camera {
            order: 1,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        bevy::camera::visibility::RenderLayers::none(),
        Transform::default(),
    )).id();

    let orbit = OrbitCamera::default();
    commands.spawn((
        ViewportCamera,
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        // Camera3d defaults to 4x MSAA. On integrated graphics that is the
        // difference between 60 and 20 fps, and the viewport is mostly lines.
        Msaa::Off,
        // Render to the viewport image
        RenderTarget::Image(viewport_image.into()),
        orbit,
        orbit.transform(),
        orbit.projection_for(16.0 / 9.0),
    ));

    commands.spawn((
        KeyLight,
        DirectionalLight {
            illuminance: 8_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(4.0, -6.0, 10.0).looking_at(Vec3::ZERO, WORLD_UP),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 2_500.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-6.0, 4.0, 3.0).looking_at(Vec3::ZERO, WORLD_UP),
    ));

    window_camera
}
