//! Picking: cast a ray against link bounding spheres.
//!
//! Bevy picking cannot be used behind egui (egui consumes the pointer
//! events), so selection ray-casts from the egui pointer position. Spheres
//! are an approximation — good enough to click a link, and honest about it.

use std::collections::HashMap;

use glam::{Mat4, Vec3};

use crate::robot::Robot;

#[derive(Clone, Debug, PartialEq)]
pub struct PickHit {
    pub link: String,
    /// Distance from the ray origin to the nearer sphere intersection.
    pub distance: f32,
}

/// Intersect `origin + t * dir` with every link's visual spheres.
/// `dir` must be normalised. `mesh_radii` overrides the radius for links
/// whose geometry is a mesh (bounds come from the loaded mesh data).
pub fn pick_link(
    robot: &Robot,
    transforms: &HashMap<String, Mat4>,
    mesh_radii: &HashMap<String, f32>,
    origin: Vec3,
    dir: Vec3,
) -> Option<PickHit> {
    let mut best: Option<PickHit> = None;
    for link in &robot.links {
        let Some(world) = transforms.get(&link.name) else { continue };
        for visual in link.draw_visuals() {
            let centre = world.transform_point3(Vec3::from_array(visual.origin.xyz));
            let radius = visual
                .geom
                .bounding_radius()
                .or_else(|| mesh_radii.get(&link.name).copied())
                .unwrap_or(0.1);
            if let Some(t) = ray_sphere(origin, dir, centre, radius) {
                if best.as_ref().map(|b| t < b.distance).unwrap_or(true) {
                    best = Some(PickHit { link: link.name.clone(), distance: t });
                }
            }
        }
    }
    best
}

fn ray_sphere(origin: Vec3, dir: Vec3, centre: Vec3, radius: f32) -> Option<f32> {
    let oc = origin - centre;
    let b = oc.dot(dir);
    let c = oc.dot(oc) - radius * radius;
    let discriminant = b * b - c;
    if discriminant < 0.0 {
        return None;
    }
    let root = discriminant.sqrt();
    let near = -b - root;
    if near >= 0.0 {
        Some(near)
    } else {
        let far = -b + root;
        (far >= 0.0).then_some(far)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fk;
    use crate::robot::{Geom, Joint, JointKind, Link, Origin, Visual};

    fn robot() -> Robot {
        let link = |name: &str| Link {
            name: name.to_string(),
            visuals: vec![Visual::new(Geom::Sphere { radius: 0.25 })],
            collision: None,
            inertial: None,
        };
        Robot {
            name: "r".into(),
            links: vec![link("base"), link("tip")],
            joints: vec![Joint {
                name: "j".into(),
                kind: JointKind::Fixed,
                motor_mode: crate::robot::MotorMode::Position,
                parent: "base".into(),
                child: "tip".into(),
                origin: Origin::new([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
                axis: [1.0, 0.0, 0.0],
                limit: None,
                damping: 0.0,
                friction: 0.0,
            }],
        }
    }

    #[test]
    fn a_ray_through_the_tip_picks_the_tip() {
        let r = robot();
        let t = fk::compute(&r, &HashMap::new()).unwrap();
        // Ray along +X from x=-2 passes through base then tip; base is nearer.
        let hit = pick_link(&r, &t, &HashMap::new(), Vec3::new(-2.0, 0.0, 0.0), Vec3::X).unwrap();
        assert_eq!(hit.link, "base");
        // Ray offset in Y can only reach the tip if aimed at it — aim directly.
        let hit = pick_link(&r, &t, &HashMap::new(), Vec3::new(1.0, -2.0, 0.0), Vec3::Y).unwrap();
        assert_eq!(hit.link, "tip");
        assert!((hit.distance - 1.75).abs() < 1e-5);
    }

    #[test]
    fn a_missing_ray_picks_nothing() {
        let r = robot();
        let t = fk::compute(&r, &HashMap::new()).unwrap();
        assert!(pick_link(&r, &t, &HashMap::new(), Vec3::new(-2.0, 5.0, 0.0), Vec3::X).is_none());
    }
}
