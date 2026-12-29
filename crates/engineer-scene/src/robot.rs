//! Robot meshes in the viewport: spawn from the domain model, drive link
//! transforms from forward kinematics, highlight the selection.
//!
//! The desktop layer owns importing (files, dialogs) and writes the loaded
//! robots into [`SceneRobots`]; this module only turns data into entities.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;
use engineer_core::{Geom, MeshData, Robot, MotorMode};

use crate::theme::{SceneTheme, ViewportSettings};

/// Robots to display plus their loaded mesh data, keyed by mesh path.
/// Bump `generation` after every change to force a rebuild.
#[derive(Resource, Clone, Debug, Default)]
pub struct SceneRobots {
    pub robots: Vec<Robot>,
    pub meshes: HashMap<String, MeshData>,
    pub generation: u64,
    /// When false (default), links render as flat grayscale boxes and URDF
    /// material colors/finishes are ignored. Enable from Settings >
    /// Graphics > Textured materials.
    pub textured: bool,
}

impl SceneRobots {
    pub fn set(&mut self, robots: Vec<Robot>, meshes: HashMap<String, MeshData>) {
        self.robots = robots;
        self.meshes = meshes;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Mesh bounding radii by link name, for picking.
    pub fn mesh_radii(&self) -> HashMap<String, f32> {
        let mut radii = HashMap::new();
        for robot in &self.robots {
            for link in &robot.links {
                for visual in link.draw_visuals() {
                    if let Geom::Mesh { path, scale } = &visual.geom {
                        if let Some(data) = self.meshes.get(path) {
                            let s = scale.iter().fold(1.0f32, |m, v| m.max(v.abs()));
                            radii.insert(link.name.clone(), data.bounding_radius() * s);
                        }
                    }
                }
            }
        }
        radii
    }
}

/// Joint values keyed by `"{robot}/{joint}"`.
///
/// Named field (not a tuple) so motor command state can live alongside
/// the positions without changing construction sites; positions are in
/// `.0` and via `get`/`for_robot` helpers.
#[derive(Resource, Clone, Debug, Default)]
pub struct JointValues {
    pub positions: std::collections::HashMap<String, f32>,
    /// Motor command modes keyed `"{robot}/{joint}"` (position/velocity/
    /// torque/disabled).
    pub motor_modes: std::collections::HashMap<String, MotorMode>,
    /// Velocity-mode commands keyed `"{robot}/{joint}"`.
    pub motor_velocities: std::collections::HashMap<String, f32>,
    /// Torque-mode commands keyed `"{robot}/{joint}"`.
    pub motor_torques: std::collections::HashMap<String, f32>,
    /// Motor enabled flags keyed `"{robot}/{joint}"`.
    pub motor_enabled: std::collections::HashMap<String, bool>,
}

impl JointValues {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn key(robot: &str, joint: &str) -> String {
        format!("{robot}/{joint}")
    }

    pub fn get(&self, robot: &str, joint: &str) -> f32 {
        self.positions
            .get(&Self::key(robot, joint))
            .copied()
            .unwrap_or(0.0)
    }

    /// Set a joint position (or motor command position) for one joint.
    pub fn set(&mut self, robot: &str, joint: &str, value: f32) {
        self.positions
            .insert(Self::key(robot, joint), value);
    }

    /// Values for one robot with the prefix stripped, ready for core FK.
    pub fn for_robot(&self, robot_name: &str) -> HashMap<String, f32> {
        let prefix = format!("{robot_name}/");
        self.positions
            .iter()
            .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|j| (j.to_string(), *v)))
            .collect()
    }

    /// Seed zero (clamped) values for movable joints that have none yet.
    /// Existing values are kept, so refreshing after an edit loses nothing.
    pub fn seed_robot(&mut self, robot: &Robot) {
        for joint in robot.movable_joints() {
            let key = Self::key(&robot.name, &joint.name);
            self.positions.entry(key.clone()).or_insert_with(|| joint.clamped(0.0));
            self.motor_modes.entry(key.clone()).or_insert(joint.motor_mode);
            self.motor_enabled.entry(key).or_insert(true);
        }
    }
}

/// What is selected in the viewport/explorer.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneSelection {
    pub robot: Option<String>,
    pub link: Option<String>,
    pub joint: Option<String>,
}

impl SceneSelection {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn label(&self) -> String {
        if let Some(joint) = &self.joint {
            format!("joint {joint}")
        } else if let Some(link) = &self.link {
            format!("link {link}")
        } else if let Some(robot) = &self.robot {
            format!("robot {robot}")
        } else {
            String::new()
        }
    }
}

/// IK target in robot-local coordinates (the scene adds the robot offset).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct IkTarget {
    pub robot: String,
    pub link: String,
    pub position: Vec3,
    pub active: bool,
}

impl IkTarget {
    pub fn world_position(&self, offset: Vec3) -> Vec3 {
        self.position + offset
    }
}

/// Marks a link root entity; carries everything FK sync needs.
#[derive(Component, Clone, Debug)]
pub struct LinkNode {
    pub robot: String,
    pub link: String,
    /// World offset separating multiple robots.
    pub offset: Vec3,
}

/// Materials belonging to one link, with their un-highlighted colours.
#[derive(Component, Clone, Debug)]
pub struct LinkMaterials {
    pub handles: Vec<Handle<StandardMaterial>>,
    pub base_colors: Vec<Color>,
}

/// Asset handles created for the current robot generation, for cleanup.
#[derive(Resource, Default)]
struct RobotAssets {
    meshes: Vec<Handle<Mesh>>,
    materials: Vec<Handle<StandardMaterial>>,
}

pub struct RobotScenePlugin;

impl Plugin for RobotScenePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneRobots>()
            .init_resource::<JointValues>()
            .init_resource::<SceneSelection>()
            .init_resource::<IkTarget>()
            .init_resource::<RobotAssets>()
            .add_systems(Update, (sync_robot_scene, sync_ik_gizmo, draw_ik_line));
    }
}

/// Marker for the IK target gizmo sphere.
#[derive(Component)]
struct IkGizmoMarker;

/// Spawn/move/despawn the IK target sphere.
#[allow(clippy::too_many_arguments)]
fn sync_ik_gizmo(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    target: Res<IkTarget>,
    theme: Res<SceneTheme>,
    nodes: Query<&LinkNode>,
    mut gizmos: Query<(Entity, &mut Transform), With<IkGizmoMarker>>,
) {
    if !target.active {
        for (entity, _) in &gizmos {
            commands.entity(entity).despawn();
        }
        return;
    }
    let offset = nodes
        .iter()
        .find(|n| n.robot == target.robot)
        .map(|n| n.offset)
        .unwrap_or(Vec3::ZERO);
    let world = target.world_position(offset);

    if let Ok((_, mut transform)) = gizmos.single_mut() {
        transform.translation = world;
        return;
    }
    let mesh = meshes.add(Mesh::from(bevy::shape::Sphere::new(0.035)));
    let material = materials.add(StandardMaterial {
        base_color: theme.accent,
        emissive: theme.accent.into(),
        emissive_exposure_weight: 1.0,
        perceptual_roughness: 0.4,
        ..default()
    });
    commands.spawn((
        IkGizmoMarker,
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_translation(world),
        Visibility::default(),
    ));
}

/// Draw the line from the end link to the IK target.
fn draw_ik_line(
    mut gizmos: Option<Gizmos>,
    target: Res<IkTarget>,
    robots: Res<SceneRobots>,
    values: Res<JointValues>,
    theme: Res<SceneTheme>,
    nodes: Query<&LinkNode>,
) {
    let Some(mut gizmos) = gizmos.take() else { return };
    if !target.active {
        return;
    }
    let Some(robot) = robots.robots.iter().find(|r| r.name == target.robot) else {
        return;
    };
    let Ok(transforms) =
        engineer_core::forward_kinematics(robot, &values.for_robot(&robot.name))
    else {
        return;
    };
    let Some(end) = transforms.get(&target.link) else { return };
    let offset = nodes
        .iter()
        .find(|n| n.robot == target.robot)
        .map(|n| n.offset)
        .unwrap_or(Vec3::ZERO);
    let from = end.transform_point3(Vec3::ZERO) + offset;
    gizmos.line(from, target.world_position(offset), theme.accent);
}

fn default_material_color(visual_color: &Option<[u8; 4]>, textured: bool) -> Color {
    match visual_color {
        Some([r, g, b, a]) if textured => Color::srgba(
            *r as f32 / 255.0,
            *g as f32 / 255.0,
            *b as f32 / 255.0,
            *a as f32 / 255.0,
        ),
        _ => Color::srgb(0.52, 0.55, 0.60),
    }
}

/// Cylinder/capsule URDF geometry runs along Z; Bevy primitives run along Y.
fn z_up_fix(geom: &Geom) -> Quat {
    match geom {
        Geom::Cylinder { .. } | Geom::Capsule { .. } => {
            Quat::from_axis_angle(Vec3::X, std::f32::consts::FRAC_PI_2)
        }
        _ => Quat::IDENTITY,
    }
}

fn mesh_handle_for(
    geom: &Geom,
    meshes_lib: &HashMap<String, MeshData>,
    assets: &mut Assets<Mesh>,
    track: &mut Vec<Handle<Mesh>>,
) -> Handle<Mesh> {
    let mesh = match geom {
        Geom::Box { size } => Mesh::from(bevy::shape::Cuboid::new(size[0], size[1], size[2])),
        Geom::Cylinder { radius, length } => {
            Mesh::from(bevy::shape::Cylinder::new(*radius, *length))
        }
        Geom::Capsule { radius, length } => {
            Mesh::from(bevy::shape::Capsule3d::new(*radius, *length))
        }
        Geom::Sphere { radius } => Mesh::from(bevy::shape::Sphere::new(*radius)),
        Geom::Mesh { path, .. } => match meshes_lib.get(path) {
            Some(data) => mesh_from_data(data),
            None => Mesh::from(bevy::shape::Cuboid::new(0.2, 0.2, 0.2)),
        },
    };
    let handle = assets.add(mesh);
    track.push(handle.clone());
    handle
}

fn mesh_from_data(data: &MeshData) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    let positions: Vec<Vec3> = data.positions.iter().map(|p| Vec3::from_array(*p)).collect();
    let normals: Vec<Vec3> = data.normals.iter().map(|p| Vec3::from_array(*p)).collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh
}

/// Rebuild/spawn/drive/highlight. One system: scenes are small, and keeping
/// generation, FK and selection in one place avoids ordering surprises.
#[allow(clippy::too_many_arguments)]
fn sync_robot_scene(
    mut commands: Commands,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut material_assets: ResMut<Assets<StandardMaterial>>,
    robots: Res<SceneRobots>,
    values: Res<JointValues>,
    selection: Res<SceneSelection>,
    theme: Res<SceneTheme>,
    viewport_settings: Res<ViewportSettings>,
    mut tracked: ResMut<RobotAssets>,
    mut links: Query<(Entity, &LinkNode, &mut Transform, Option<&LinkMaterials>), With<LinkNode>>,
    mut built_generation: Local<u64>,
    mut last_selection: Local<Option<SceneSelection>>,
) {
    if robots.generation != *built_generation {
        rebuild(
            &mut commands,
            &mut mesh_assets,
            &mut material_assets,
            &robots,
            &mut tracked,
            &links,
        );
        *built_generation = robots.generation;
        *last_selection = None;
    }

    // Forward kinematics → transforms.
    let offsets: HashMap<String, Vec3> = links
        .iter()
        .map(|(_, node, _, _)| (node.robot.clone(), node.offset))
        .collect();
    let mut all_transforms: HashMap<String, HashMap<String, glam::Mat4>> = HashMap::new();
    for robot in &robots.robots {
        match engineer_core::forward_kinematics(robot, &values.for_robot(&robot.name)) {
            Ok(t) => {
                all_transforms.insert(robot.name.clone(), t);
            }
            Err(e) => warn!("FK failed for robot '{}': {e}", robot.name),
        }
    }
    for (_, node, mut transform, _) in &mut links {
        let Some(per_robot) = all_transforms.get(&node.robot) else { continue };
        let Some(world) = per_robot.get(&node.link) else { continue };
        let (scale, rotation, translation) = world.to_scale_rotation_translation();
        let offset = offsets.get(&node.robot).copied().unwrap_or(Vec3::ZERO);
        *transform = Transform {
            translation: translation + offset,
            rotation: Quat::from_array(rotation.to_array()),
            scale,
        };
    }

    // Selection highlight (only when it changed).
    let current: SceneSelection = selection.clone();
    if last_selection.as_ref() != Some(&current) {
        apply_highlight(&current, &theme, viewport_settings.selection_strength, &links, &mut material_assets);
        *last_selection = Some(current);
    }
}

fn apply_highlight(
    selection: &SceneSelection,
    theme: &SceneTheme,
    strength: f32,
    links: &Query<(Entity, &LinkNode, &mut Transform, Option<&LinkMaterials>), With<LinkNode>>,
    materials: &mut Assets<StandardMaterial>,
) {
    for (_, node, _, mats) in links {
        let Some(mats) = mats else { continue };
        let selected = selection.robot.as_deref() == Some(node.robot.as_str())
            && selection.link.as_deref() == Some(node.link.as_str());
        for (handle, base) in mats.handles.iter().zip(mats.base_colors.iter()) {
            if let Some(mut material) = materials.get_mut(handle) {
                if selected {
                    material.base_color = base.lighter(0.25);
                    // Emissive is linear RGBA with no intensity knob in 0.20;
                    // bake the strength into the colour.
                    let lin: LinearRgba = theme.accent.into();
                    let factor = 0.55 * (0.25 + strength.clamp(0.0, 1.0));
                    material.emissive = LinearRgba::new(
                        lin.red * factor,
                        lin.green * factor,
                        lin.blue * factor,
                        lin.alpha,
                    );
                } else {
                    material.base_color = *base;
                    material.emissive = LinearRgba::BLACK;
                }
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn rebuild(
    commands: &mut Commands,
    mesh_assets: &mut Assets<Mesh>,
    material_assets: &mut Assets<StandardMaterial>,
    robots: &SceneRobots,
    tracked: &mut RobotAssets,
    links: &Query<(Entity, &LinkNode, &mut Transform, Option<&LinkMaterials>), With<LinkNode>>,
) {
    for (entity, _, _, _) in links {
        commands.entity(entity).despawn();
    }
    for handle in tracked.meshes.drain(..) {
        mesh_assets.remove(&handle);
    }
    for handle in tracked.materials.drain(..) {
        material_assets.remove(&handle);
    }

    let offsets = robot_offsets(&robots.robots);
    for (robot_index, robot) in robots.robots.iter().enumerate() {
        let offset = offsets[robot_index];
        let mut mesh_track = Vec::new();
        let mut material_track = Vec::new();

        for link in &robot.links {
            let mut handles = Vec::new();
            let mut base_colors = Vec::new();
            let link_entity = commands
                .spawn((
                    LinkNode {
                        robot: robot.name.clone(),
                        link: link.name.clone(),
                        offset,
                    },
                    Transform::from_translation(offset),
                    Visibility::default(),
                ))
                .id();

            for visual in link.draw_visuals() {
                let base = default_material_color(&visual.color, robots.textured);
                let material_handle = material_assets.add(StandardMaterial {
                    base_color: base,
                    perceptual_roughness: if robots.textured { 0.45 } else { 0.85 },
                    metallic: if robots.textured { 0.1 } else { 0.0 },
                    ..default()
                });
                material_track.push(material_handle.clone());
                handles.push(material_handle.clone());
                base_colors.push(base);

                let mesh_handle = mesh_handle_for(&visual.geom, &robots.meshes, mesh_assets, &mut mesh_track);
                let scale = match &visual.geom {
                    Geom::Mesh { scale, .. } => Vec3::from_array(*scale),
                    _ => Vec3::ONE,
                };
                let transform = Transform {
                    translation: Vec3::from_array(visual.origin.xyz),
                    rotation: visual.origin.quat() * z_up_fix(&visual.geom),
                    scale,
                };
                commands.spawn((
                    ChildOf(link_entity),
                    Mesh3d(mesh_handle),
                    MeshMaterial3d(material_handle),
                    transform,
                    Visibility::default(),
                ));
            }

            if !handles.is_empty() {
                commands.entity(link_entity).insert(LinkMaterials {
                    handles,
                    base_colors,
                });
            }
        }

        tracked.meshes.extend(mesh_track);
        tracked.materials.extend(material_track);
    }
}

fn zero_pose_radius(robot: &Robot) -> f32 {
    match engineer_core::forward_kinematics(robot, &HashMap::new()) {
        Ok(t) => engineer_core::bounding_sphere(robot, &t)
            .map(|(_, r)| r)
            .unwrap_or(0.5),
        Err(_) => 0.5,
    }
}

/// World offset of each robot, laid out along +X clear of its neighbours.
pub fn robot_offsets(robots: &[Robot]) -> Vec<Vec3> {
    let mut offsets = Vec::with_capacity(robots.len());
    let mut x = 0.0f32;
    for robot in robots {
        offsets.push(Vec3::new(x, 0.0, 0.0));
        x += zero_pose_radius(robot) * 2.0 + 0.5;
    }
    offsets
}

/// Bounding sphere of every robot together (for camera Fit), including offsets.
pub fn scene_bounds(robots: &SceneRobots, values: &JointValues) -> Option<(Vec3, f32)> {
    let mut spheres: Vec<(Vec3, f32)> = Vec::new();
    let offsets = robot_offsets(&robots.robots);
    for (robot, offset) in robots.robots.iter().zip(offsets.iter()) {
        if let Ok(t) = engineer_core::forward_kinematics(robot, &values.for_robot(&robot.name)) {
            if let Some((c, r)) = engineer_core::bounding_sphere(robot, &t) {
                spheres.push((c + *offset, r));
            }
        }
    }
    if spheres.is_empty() {
        return None;
    }
    let centre = spheres.iter().map(|(c, _)| *c).sum::<Vec3>() / spheres.len() as f32;
    let radius = spheres
        .iter()
        .map(|(c, r)| (*c - centre).length() + *r)
        .fold(0.0f32, f32::max);
    Some((centre, radius.max(0.1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engineer_core::{Geom, Joint, JointKind, Link, Origin, Visual};

    fn test_robot() -> Robot {
        Robot {
            name: "arm".into(),
            links: vec![
                Link {
                    name: "base".into(),
                    visuals: vec![Visual::new(Geom::Box { size: [0.2, 0.2, 0.1] })],
                    collision: None,
                    inertial: None,
                },
                Link {
                    name: "tip".into(),
                    visuals: vec![Visual::new(Geom::Sphere { radius: 0.1 })],
                    collision: None,
                    inertial: None,
                },
            ],
            joints: vec![Joint {
                name: "j1".into(),
                kind: JointKind::Revolute,
                motor_mode: engineer_core::MotorMode::Position,
                parent: "base".into(),
                child: "tip".into(),
                origin: Origin::new([0.0, 0.0, 0.5], [0.0, 0.0, 0.0]),
                axis: [0.0, 0.0, 1.0],
                limit: None,
                damping: 0.0,
                friction: 0.0,
            }],
        }
    }

    #[test]
    fn joint_value_keys_round_trip() {
        let robot = test_robot();
        let mut values = JointValues::default();
        values.seed_robot(&robot);
        values.positions.insert(JointValues::key("arm", "j1"), 1.2);
        values.positions.insert(JointValues::key("other", "j1"), 9.0);
        let for_arm = values.for_robot("arm");
        assert_eq!(for_arm.get("j1"), Some(&1.2));
        assert_eq!(for_arm.len(), 1);
    }

    #[test]
    fn selection_label_names_the_kind() {
        let s = SceneSelection {
            robot: Some("arm".into()),
            link: Some("tip".into()),
            joint: None,
        };
        assert_eq!(s.label(), "link tip");
        let s = SceneSelection {
            robot: Some("arm".into()),
            link: Some("tip".into()),
            joint: Some("j1".into()),
        };
        assert_eq!(s.label(), "joint j1");
        assert_eq!(SceneSelection::default().label(), "");
    }

    #[test]
    fn untextured_materials_are_gray_regardless_of_urdf_color() {
        let red = Some([255, 0, 0, 255]);
        assert_eq!(
            default_material_color(&red, false),
            Color::srgb(0.52, 0.55, 0.60)
        );
        assert_eq!(
            default_material_color(&red, true),
            Color::srgba(1.0, 0.0, 0.0, 1.0)
        );
        assert!(!SceneRobots::default().textured, "textured off by default");
    }

    #[test]
    fn z_up_fix_only_rotates_cylinders() {
        assert_eq!(z_up_fix(&Geom::Box { size: [1.0; 3] }), Quat::IDENTITY);
        assert_ne!(
            z_up_fix(&Geom::Cylinder { radius: 1.0, length: 2.0 }),
            Quat::IDENTITY
        );
    }

    #[test]
    fn fk_drives_spawned_link_transforms() {
        use bevy::asset::AssetApp;

        // base --(j1: revolute about Z at z=0.5)--> tip --(fixed +0.4 X)--> tool
        let mut robot = test_robot();
        robot.links.push(Link {
            name: "tool".into(),
            visuals: vec![Visual::new(Geom::Sphere { radius: 0.05 })],
            collision: None,
            inertial: None,
        });
        robot.joints.push(Joint {
            name: "mount".into(),
            kind: JointKind::Fixed,
            motor_mode: engineer_core::MotorMode::Position,
            parent: "tip".into(),
            child: "tool".into(),
            origin: Origin::new([0.4, 0.0, 0.0], [0.0, 0.0, 0.0]),
            axis: [1.0, 0.0, 0.0],
            limit: None,
            damping: 0.0,
            friction: 0.0,
        });

        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        app.init_resource::<SceneTheme>();
        app.init_resource::<ViewportSettings>();
        app.add_plugins(RobotScenePlugin);

        let mut robots = SceneRobots::default();
        robots.set(vec![robot], HashMap::new());
        app.insert_resource(robots);

        let mut values = JointValues::default();
        values.positions.insert("arm/j1".to_string(), std::f32::consts::FRAC_PI_2);
        app.insert_resource(values);

        app.update();
        app.update();

        let world = app.world_mut();
        let mut query = world.query::<(&LinkNode, &Transform)>();
        let positions: HashMap<String, Vec3> = query
            .iter(world)
            .map(|(node, t)| (node.link.clone(), t.translation))
            .collect();
        assert_eq!(positions.len(), 3, "base, tip and tool link nodes");
        // +90° about Z maps the tool's +X offset onto +Y, at height 0.5.
        let tool = positions["tool"];
        assert!(
            (tool - Vec3::new(0.0, 0.4, 0.5)).length() < 1e-4,
            "tool at {tool}"
        );
        assert!((positions["base"] - Vec3::ZERO).length() < 1e-6);
    }
}
