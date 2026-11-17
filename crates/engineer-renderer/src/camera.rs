use engineer_core::{fk, Geom, World};
use glam::{Mat4, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraPreset {
    Isometric,
    Top,
    Front,
    Right,
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionMode {
    Perspective,
    Orthographic,
}

#[derive(Debug, Clone)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub radius: f32,
    pub fov_y_deg: f32,
    pub projection: ProjectionMode,
    pub ortho_height: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: -0.785398, // -45 degrees (view from +X, -Y looking towards origin)
            pitch: 0.61548,  // 35.26 degrees (standard isometric elevation)
            radius: 3.0,
            fov_y_deg: 45.0,
            projection: ProjectionMode::Perspective,
            ortho_height: 3.0,
        }
    }
}

impl Camera {
    pub fn new() -> Self {
        Self::default()
    }

    /// In Z-up coordinate system:
    /// Z is vertical (elevation from XY ground plane).
    /// X and Y form the ground plane.
    pub fn eye(&self) -> Vec3 {
        let offset = Vec3::new(
            self.radius * self.pitch.cos() * self.yaw.cos(),
            self.radius * self.pitch.cos() * self.yaw.sin(),
            self.radius * self.pitch.sin(),
        );
        self.target + offset
    }

    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.yaw += delta_yaw;
        self.pitch = (self.pitch + delta_pitch).clamp(-1.54, 1.54);
    }

    pub fn pan(&mut self, delta_screen_x: f32, delta_screen_y: f32) {
        let eye = self.eye();
        let forward = (self.target - eye).normalize_or_zero();
        let world_up = if self.pitch.abs() > 1.50 {
            if self.pitch > 0.0 { -Vec3::Y } else { Vec3::Y }
        } else {
            Vec3::Z
        };
        let right = forward.cross(world_up).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();

        let scale = match self.projection {
            ProjectionMode::Perspective => self.radius * 0.002,
            ProjectionMode::Orthographic => self.ortho_height * 0.002,
        };

        let move_vec = right * (-delta_screen_x * scale) + up * (delta_screen_y * scale);
        self.target += move_vec;
    }

    pub fn zoom(&mut self, factor: f32) {
        match self.projection {
            ProjectionMode::Perspective => {
                self.radius = (self.radius * factor).clamp(0.01, 1000.0);
            }
            ProjectionMode::Orthographic => {
                self.ortho_height = (self.ortho_height * factor).clamp(0.01, 1000.0);
                self.radius = (self.radius * factor).clamp(0.01, 1000.0);
            }
        }
    }

    pub fn set_preset(&mut self, preset: CameraPreset) {
        match preset {
            CameraPreset::Top => {
                self.yaw = 0.0;
                self.pitch = 1.54; // View from directly above (+Z)
            }
            CameraPreset::Front => {
                self.yaw = -std::f32::consts::FRAC_PI_2; // View along +Y towards origin
                self.pitch = 0.0;
            }
            CameraPreset::Right => {
                self.yaw = std::f32::consts::PI; // View along +X towards origin
                self.pitch = 0.0;
            }
            CameraPreset::Isometric | CameraPreset::Reset => {
                self.yaw = -0.785398;
                self.pitch = 0.61548;
            }
        }
    }

    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye();
        let up = if self.pitch.abs() > 1.50 {
            if self.pitch > 0.0 { -Vec3::Y } else { Vec3::Y }
        } else {
            Vec3::Z
        };
        Mat4::look_at_rh(eye, self.target, up)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        let aspect = aspect.max(0.01);
        match self.projection {
            ProjectionMode::Perspective => {
                Mat4::perspective_rh(self.fov_y_deg.to_radians(), aspect, 0.01, 1000.0)
            }
            ProjectionMode::Orthographic => {
                let half_h = self.ortho_height * 0.5;
                let half_w = half_h * aspect;
                Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, 0.01, 1000.0)
            }
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    /// Calculate a ray in world space from camera through screen NDC coordinates (-1..1)
    pub fn screen_to_ray(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> (Vec3, Vec3) {
        let inv_vp = self.view_proj(aspect).inverse();
        let p_near = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 0.0));
        let p_far = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 1.0));
        let dir = (p_far - p_near).normalize_or_zero();
        (p_near, dir)
    }

    pub fn frame_fit(world: &World, model_scale: f32) -> (Vec3, f32) {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;

        let scale = model_scale.max(1e-4);
        let scale_mat = Mat4::from_scale(Vec3::splat(scale));

        for inst in &world.robot_instances {
            let tf = fk(&inst.robot);
            let offset = Mat4::from_translation(Vec3::from(inst.position));
            for link in &inst.robot.links {
                let base = tf.get(&link.name).copied().unwrap_or(Mat4::IDENTITY);
                for vis in &link.visuals {
                    let origin = Mat4::from_rotation_translation(
                        vis.origin_r_quat(),
                        vis.origin_t_vec(),
                    );
                    let full_tf = scale_mat * (offset * base * origin);
                    let p = full_tf.transform_point3(Vec3::ZERO);

                    let half_size = match &vis.geom {
                        Geom::Box { size } => Vec3::from(*size) * 0.5 * scale,
                        Geom::Sphere { radius } => Vec3::splat(*radius * scale),
                        Geom::Cylinder { radius, length } => {
                            Vec3::new(*radius * scale, *radius * scale, *length * 0.5 * scale)
                        }
                        Geom::Mesh { scale: s, .. } => Vec3::from(*s).abs() * 0.5 * scale,
                    };

                    min = min.min(p - half_size);
                    max = max.max(p + half_size);
                    any = true;
                }
            }
        }

        for obj in &world.objects {
            let p = Vec3::from(obj.position) * scale;
            min = min.min(p - Vec3::splat(0.15 * scale));
            max = max.max(p + Vec3::splat(0.15 * scale));
            any = true;
        }

        if !any {
            return (Vec3::ZERO, 2.5);
        }

        let center = (min + max) * 0.5;
        let extent = (max - min).length() * 0.5;
        let radius = extent.max(0.1) * 2.2;
        (center, radius.clamp(0.1, 500.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_camera_default_z_up() {
        let cam = Camera::default();
        assert_eq!(cam.target, Vec3::ZERO);
        assert!((cam.radius - 3.0).abs() < 1e-4);
        assert_eq!(cam.projection, ProjectionMode::Perspective);
        let eye = cam.eye();
        // In Z-up, default elevation gives positive Z (above ground plane)
        assert!(eye.z > 0.0, "Camera eye must have positive Z in Z-up!");
        assert!((eye.distance(cam.target) - cam.radius).abs() < 1e-3);
    }

    #[test]
    fn test_camera_top_preset_z_up() {
        let mut cam = Camera::default();
        cam.set_preset(CameraPreset::Top);
        let eye = cam.eye();
        // Top view: eye is directly along +Z
        assert!(eye.z > 2.9, "Top view eye must be along +Z");
        assert!(eye.x.abs() < 0.2);
        assert!(eye.y.abs() < 0.2);
    }

    #[test]
    fn test_camera_orbit_z_up() {
        let mut cam = Camera::default();
        let initial_yaw = cam.yaw;
        cam.orbit(0.5, 0.2);
        assert!((cam.yaw - (initial_yaw + 0.5)).abs() < 1e-4);
        cam.orbit(0.0, 10.0);
        assert!(cam.pitch <= 1.54);
        cam.orbit(0.0, -20.0);
        assert!(cam.pitch >= -1.54);
    }

    #[test]
    fn test_camera_pan() {
        let mut cam = Camera::default();
        let prev_target = cam.target;
        cam.pan(100.0, 50.0);
        assert_ne!(cam.target, prev_target);
        let eye = cam.eye();
        assert!((eye.distance(cam.target) - cam.radius).abs() < 1e-3);
    }

    #[test]
    fn test_camera_zoom() {
        let mut cam = Camera::default();
        cam.zoom(0.5);
        assert!((cam.radius - 1.5).abs() < 1e-4);
        cam.zoom(2.0);
        assert!((cam.radius - 3.0).abs() < 1e-4);
    }

    #[test]
    fn test_camera_projection_matrices() {
        let mut cam = Camera::default();
        let vp_persp = cam.view_proj(1.6);
        assert!(vp_persp.is_finite());
        assert_ne!(vp_persp, Mat4::IDENTITY);

        cam.projection = ProjectionMode::Orthographic;
        let vp_ortho = cam.view_proj(1.6);
        assert!(vp_ortho.is_finite());
        assert_ne!(vp_ortho, Mat4::IDENTITY);
        assert_ne!(vp_persp, vp_ortho);
    }

    #[test]
    fn test_frame_fit_with_scale() {
        let world = World::new();
        let (center, radius1) = Camera::frame_fit(&world, 1.0);
        assert_eq!(center, Vec3::ZERO);
        assert!(radius1 >= 1.0);

        let (_, radius2) = Camera::frame_fit(&world, 10.0);
        assert!(radius2 >= radius1);
    }

    #[test]
    fn test_screen_to_ray() {
        let cam = Camera::default();
        let (origin, dir) = cam.screen_to_ray(0.0, 0.0, 1.0);
        assert!(origin.is_finite());
        assert!(dir.is_finite());
        assert!((dir.length() - 1.0).abs() < 1e-3);
    }
}
