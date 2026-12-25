//! Orbit camera for the engineering viewport.
//!
//! The world is Z-up, because that is what robotics and CAD users expect
//! (ROS, URDF, most CAD packages). Bevy's default is Y-up, so every place
//! that needs "up" uses [`WORLD_UP`] rather than `Vec3::Y`.

use bevy::prelude::*;

/// Up direction for the engineering world.
pub const WORLD_UP: Vec3 = Vec3::Z;

/// How far the camera may look down or up before the up-vector becomes
/// degenerate and `looking_at` produces a NaN basis.
pub const PITCH_LIMIT: f32 = 89.0 * std::f32::consts::PI / 180.0;

/// Minimum and maximum orbit radius, in metres.
pub const MIN_DISTANCE: f32 = 0.05;
pub const MAX_DISTANCE: f32 = 10_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectionMode {
    #[default]
    Perspective,
    Orthographic,
}

impl ProjectionMode {
    pub fn label(self) -> &'static str {
        match self {
            ProjectionMode::Perspective => "Perspective",
            ProjectionMode::Orthographic => "Orthographic",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            ProjectionMode::Perspective => ProjectionMode::Orthographic,
            ProjectionMode::Orthographic => ProjectionMode::Perspective,
        }
    }
}

/// Standard views, matching what the viewport toolbar offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraPreset {
    Isometric,
    Top,
    Front,
    Right,
}

impl CameraPreset {
    pub const ALL: [CameraPreset; 4] = [
        CameraPreset::Isometric,
        CameraPreset::Top,
        CameraPreset::Front,
        CameraPreset::Right,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CameraPreset::Isometric => "Iso",
            CameraPreset::Top => "Top",
            CameraPreset::Front => "Front",
            CameraPreset::Right => "Right",
        }
    }

    /// Yaw and pitch in radians. Yaw is measured from `+X` towards `+Y`.
    pub fn yaw_pitch(self) -> (f32, f32) {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            // True isometric: 45° around, 35.264° up.
            CameraPreset::Isometric => (PI / 4.0, 35.264 * PI / 180.0),
            // Not quite straight down, so `looking_at` keeps a valid basis.
            CameraPreset::Top => (-FRAC_PI_2, PITCH_LIMIT),
            CameraPreset::Front => (-FRAC_PI_2, 0.0),
            CameraPreset::Right => (0.0, 0.0),
        }
    }
}

/// A turntable camera: always looking at `target`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    /// Radians, measured from `+X` towards `+Y`.
    pub yaw: f32,
    /// Radians above the XY plane, clamped to [`PITCH_LIMIT`].
    pub pitch: f32,
    pub distance: f32,
    pub projection: ProjectionMode,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        let (yaw, pitch) = CameraPreset::Isometric.yaw_pitch();
        Self {
            target: Vec3::ZERO,
            yaw,
            pitch,
            distance: 8.0,
            projection: ProjectionMode::Perspective,
        }
    }
}

impl OrbitCamera {
    pub fn with_preset(preset: CameraPreset) -> Self {
        let mut camera = Self::default();
        camera.set_preset(preset);
        camera
    }

    pub fn set_preset(&mut self, preset: CameraPreset) {
        let (yaw, pitch) = preset.yaw_pitch();
        self.yaw = yaw;
        self.pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Direction from the target towards the camera.
    pub fn direction(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * cy, cp * sy, sp)
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.direction() * self.distance
    }

    pub fn transform(&self) -> Transform {
        Transform::from_translation(self.eye()).looking_at(self.target, WORLD_UP)
    }

    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.yaw += delta_yaw;
        self.pitch = (self.pitch + delta_pitch).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Zoom by a multiplicative factor; values above 1 move away.
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Pan in the camera's screen plane, scaled so the motion feels constant
    /// at any distance.
    pub fn pan(&mut self, delta: Vec2) {
        let forward = (self.target - self.eye()).normalize_or_zero();
        let right = forward.cross(WORLD_UP).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        let scale = self.distance * 0.0016;
        self.target += (-right * delta.x + up * delta.y) * scale;
    }

    /// Frame a sphere of `radius` metres centred on `centre`.
    pub fn frame(&mut self, centre: Vec3, radius: f32) {
        self.target = centre;
        self.distance = (radius * 2.8).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Right and up vectors of the view, for screen-space manipulation
    /// (picking rays, gizmo dragging, panning).
    pub fn screen_axes(&self) -> (Vec3, Vec3) {
        let forward = (self.target - self.eye()).normalize_or_zero();
        let mut right = forward.cross(WORLD_UP);
        if right.length_squared() < 1e-8 {
            right = forward.cross(Vec3::Y);
        }
        let right = right.normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        (right, up)
    }

    /// Picking ray through a viewport-relative point.
    ///
    /// `ndc` is (0..1, 0..1), x left→right, y top→bottom (egui convention).
    /// Returns (origin, normalised direction).
    pub fn ray(&self, ndc: Vec2, aspect: f32) -> (Vec3, Vec3) {
        let forward = (self.target - self.eye()).normalize_or_zero();
        let (right, up) = self.screen_axes();
        let sx = ndc.x * 2.0 - 1.0;
        let sy = 1.0 - ndc.y * 2.0;
        match self.projection {
            ProjectionMode::Perspective => {
                let tan_half = (45f32.to_radians() * 0.5).tan();
                let dir = (forward + right * (sx * tan_half * aspect.max(0.01)) + up * (sy * tan_half))
                    .normalize_or_zero();
                (self.eye(), dir)
            }
            ProjectionMode::Orthographic => {
                let half_height = self.distance * 0.45;
                let origin = self.eye()
                    + right * (sx * half_height * aspect.max(0.01))
                    + up * (sy * half_height);
                (origin, forward)
            }
        }
    }

    pub fn projection_for(&self, aspect_ratio: f32) -> Projection {
        match self.projection {
            ProjectionMode::Perspective => Projection::Perspective(PerspectiveProjection {
                fov: 45f32.to_radians(),
                aspect_ratio: aspect_ratio.max(0.01),
                near: 0.01,
                far: 50_000.0,
                ..default()
            }),
            ProjectionMode::Orthographic => {
                // Keep the apparent size of the model roughly constant when
                // switching between projections.
                Projection::Orthographic(OrthographicProjection {
                    scale: (self.distance * 0.45).max(0.01),
                    near: -50_000.0,
                    far: 50_000.0,
                    ..OrthographicProjection::default_3d()
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn yaw_zero_looks_from_positive_x() {
        let mut camera = OrbitCamera::default();
        camera.yaw = 0.0;
        camera.pitch = 0.0;
        camera.distance = 10.0;
        assert!(approx(camera.eye(), Vec3::new(10.0, 0.0, 0.0)));
    }

    #[test]
    fn top_preset_is_clamped_and_finite() {
        let camera = OrbitCamera::with_preset(CameraPreset::Top);
        assert!(camera.pitch <= PITCH_LIMIT + 1e-6);
        let transform = camera.transform();
        assert!(transform.translation.is_finite());
        assert!(transform.rotation.is_finite());
    }

    #[test]
    fn every_preset_produces_a_finite_transform() {
        for preset in CameraPreset::ALL {
            let camera = OrbitCamera::with_preset(preset);
            let t = camera.transform();
            assert!(t.translation.is_finite(), "{preset:?} translation");
            assert!(t.rotation.is_finite(), "{preset:?} rotation");
            assert!(
                (t.translation - camera.target).length() > 0.1,
                "{preset:?} camera sat on its target"
            );
        }
    }

    #[test]
    fn pitch_is_clamped_when_orbiting() {
        let mut camera = OrbitCamera::default();
        camera.orbit(0.0, 10.0);
        assert!((camera.pitch - PITCH_LIMIT).abs() < 1e-6);
        camera.orbit(0.0, -20.0);
        assert!((camera.pitch + PITCH_LIMIT).abs() < 1e-6);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut camera = OrbitCamera::default();
        for _ in 0..200 {
            camera.zoom(0.5);
        }
        assert!(camera.distance >= MIN_DISTANCE);
        for _ in 0..200 {
            camera.zoom(2.0);
        }
        assert!(camera.distance <= MAX_DISTANCE);
    }

    #[test]
    fn framing_a_model_sets_target_and_distance() {
        let mut camera = OrbitCamera::default();
        camera.frame(Vec3::new(0.0, 0.0, 0.5), 2.0);
        assert!(approx(camera.target, Vec3::new(0.0, 0.0, 0.5)));
        assert!((camera.distance - 5.6).abs() < 1e-4);
    }

    #[test]
    fn projection_switches_mode() {
        let mut camera = OrbitCamera::default();
        let p = camera.projection_for(1.5);
        assert!(matches!(p, Projection::Perspective(_)));
        camera.projection = ProjectionMode::Orthographic;
        let p = camera.projection_for(1.5);
        assert!(matches!(p, Projection::Orthographic(_)));
    }

    #[test]
    fn centre_ray_points_at_the_target() {
        let camera = OrbitCamera::default();
        let (origin, dir) = camera.ray(Vec2::new(0.5, 0.5), 16.0 / 9.0);
        assert!(approx(origin, camera.eye()));
        let to_target = (camera.target - origin).normalize();
        assert!((dir - to_target).length() < 1e-5);
    }

    #[test]
    fn corner_rays_are_normalised_and_spread() {
        let camera = OrbitCamera::default();
        let (_, left) = camera.ray(Vec2::new(0.0, 0.5), 1.0);
        let (_, right) = camera.ray(Vec2::new(1.0, 0.5), 1.0);
        assert!((left.length() - 1.0).abs() < 1e-5);
        assert!(left.dot(right) < 0.99, "corner rays should differ");
    }
}
