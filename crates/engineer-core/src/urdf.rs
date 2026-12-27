//! URDF import: XML (via `urdf-rs`) → [`Robot`], with diagnostics.
//!
//! Importing never fails silently: every recovery (missing mesh, unsupported
//! joint type, structural problem) becomes a diagnostic string the UI puts
//! in the console.

use std::path::{Path, PathBuf};

use crate::robot::{
    Geom, Inertial, Joint, JointKind, JointLimit, Link, Origin, Robot, Visual,
};

#[derive(Debug)]
pub struct ImportReport {
    pub robot: Robot,
    pub diagnostics: Vec<String>,
}

#[derive(Debug)]
pub enum ImportError {
    /// The XML could not be parsed as URDF.
    Parse(String),
    /// The file could not be read.
    Io(std::io::Error),
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::Parse(m) => write!(f, "could not parse URDF: {m}"),
            ImportError::Io(e) => write!(f, "could not read URDF file: {e}"),
        }
    }
}

impl std::error::Error for ImportError {}

impl From<std::io::Error> for ImportError {
    fn from(e: std::io::Error) -> Self {
        ImportError::Io(e)
    }
}

/// Import a URDF file from disk, resolving mesh paths relative to it.
pub fn import_file(path: &Path) -> Result<ImportReport, ImportError> {
    let text = std::fs::read_to_string(path)?;
    let base_dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    import_str(&text, &base_dir)
}

/// Import URDF text whose relative references live under `base_dir`.
pub fn import_str(xml: &str, base_dir: &Path) -> Result<ImportReport, ImportError> {
    let parsed = urdf_rs::read_from_string(xml).map_err(|e| ImportError::Parse(e.to_string()))?;
    let mut diagnostics: Vec<String> = Vec::new();

    let links: Vec<Link> = parsed
        .links
        .iter()
        .map(|l| {
            let visuals: Vec<Visual> = l
                .visual
                .iter()
                .map(|v| convert_visual(&v.origin, &v.geometry, v.material.as_ref(), base_dir, &mut diagnostics))
                .collect();
            let collision = l.collision.first().map(|c| {
                convert_visual(&c.origin, &c.geometry, None, base_dir, &mut diagnostics)
            });
            let inertial = convert_inertial(&l.inertial);
            Link { name: l.name.clone(), visuals, collision, inertial }
        })
        .collect();

    let joints: Vec<Joint> = parsed
        .joints
        .iter()
        .map(|j| convert_joint(j, &mut diagnostics))
        .collect();

    let robot = Robot { name: parsed.name.clone(), links, joints };
    diagnostics.extend(robot.validate());
    Ok(ImportReport { robot, diagnostics })
}

fn vec3(v: &[f64; 3]) -> [f32; 3] {
    [v[0] as f32, v[1] as f32, v[2] as f32]
}

fn origin(p: &urdf_rs::Pose) -> Origin {
    Origin::new(vec3(&p.xyz.0), vec3(&p.rpy.0))
}

fn convert_geom(g: &urdf_rs::Geometry, base_dir: &Path, diagnostics: &mut Vec<String>) -> Geom {
    match g {
        urdf_rs::Geometry::Box { size } => Geom::Box { size: vec3(&size.0) },
        urdf_rs::Geometry::Cylinder { radius, length } => Geom::Cylinder {
            radius: *radius as f32,
            length: *length as f32,
        },
        urdf_rs::Geometry::Capsule { radius, length } => Geom::Capsule {
            radius: *radius as f32,
            length: *length as f32,
        },
        urdf_rs::Geometry::Sphere { radius } => Geom::Sphere { radius: *radius as f32 },
        urdf_rs::Geometry::Mesh { filename, scale } => {
            let resolved = resolve_mesh_path(filename, base_dir);
            if !resolved.exists() {
                let name = Path::new(filename)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| filename.clone());
                diagnostics.push(format!("mesh '{name}' not found (looked for {})", resolved.display()));
            }
            Geom::Mesh {
                path: resolved.to_string_lossy().into_owned(),
                scale: scale.as_ref().map(|s| vec3(&s.0)).unwrap_or([1.0, 1.0, 1.0]),
            }
        }
    }
}

fn convert_visual(
    pose: &urdf_rs::Pose,
    geometry: &urdf_rs::Geometry,
    material: Option<&urdf_rs::Material>,
    base_dir: &Path,
    diagnostics: &mut Vec<String>,
) -> Visual {
    let color = material.and_then(|m| m.color.as_ref()).map(|c| {
        let rgba = c.rgba.0;
        [
            (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba[3].clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    });
    Visual {
        origin: origin(pose),
        geom: convert_geom(geometry, base_dir, diagnostics),
        color,
    }
}

fn convert_inertial(i: &urdf_rs::Inertial) -> Option<Inertial> {
    let mass = i.mass.value as f32;
    let inertia = [
        i.inertia.ixx as f32,
        i.inertia.ixy as f32,
        i.inertia.ixz as f32,
        i.inertia.iyy as f32,
        i.inertia.iyz as f32,
        i.inertia.izz as f32,
    ];
    if mass == 0.0 && inertia.iter().all(|v| *v == 0.0) {
        return None;
    }
    Some(Inertial { origin: origin(&i.origin), mass, inertia })
}

fn convert_joint(j: &urdf_rs::Joint, diagnostics: &mut Vec<String>) -> Joint {
    let kind = match &j.joint_type {
        urdf_rs::JointType::Revolute => JointKind::Revolute,
        urdf_rs::JointType::Continuous => JointKind::Continuous,
        urdf_rs::JointType::Prismatic => JointKind::Prismatic,
        urdf_rs::JointType::Fixed => JointKind::Fixed,
        other => {
            diagnostics.push(format!(
                "joint '{}' has unsupported type '{other:?}'; treated as fixed",
                j.name
            ));
            JointKind::Fixed
        }
    };

    // urdf-rs reports an omitted <limit> as all zeros. A genuine 0..0 limit
    // would freeze the joint, which is indistinguishable and far rarer, so
    // all-zero means "no limit element was present".
    let raw = &j.limit;
    let no_limit = raw.lower == 0.0 && raw.upper == 0.0 && raw.effort == 0.0 && raw.velocity == 0.0;
    let limit = if no_limit || kind == JointKind::Fixed {
        None
    } else {
        Some(JointLimit {
            lower: raw.lower as f32,
            upper: raw.upper as f32,
            effort: raw.effort as f32,
            velocity: raw.velocity as f32,
        })
    };

    Joint {
        name: j.name.clone(),
        kind,
        motor_mode: crate::robot::MotorMode::Position,
        parent: j.parent.link.clone(),
        child: j.child.link.clone(),
        origin: origin(&j.origin),
        axis: vec3(&j.axis.xyz.0),
        limit,
        damping: j.dynamics.as_ref().map(|d| d.damping as f32).unwrap_or(0.0),
        friction: j.dynamics.as_ref().map(|d| d.friction as f32).unwrap_or(0.0),
    }
}

/// Resolve a URDF mesh filename to a concrete path.
///
/// Handles `file://`, absolute paths, plain relatives, and `package://`
/// (searched under the URDF directory, its parent, and a directory named
/// after the package). Falls back to the most likely candidate so the
/// diagnostic can name what was looked for.
pub fn resolve_mesh_path(filename: &str, base_dir: &Path) -> PathBuf {
    let cleaned = filename.strip_prefix("file://").unwrap_or(filename);

    if let Some(rest) = cleaned.strip_prefix("package://") {
        let mut parts = rest.splitn(2, '/');
        let package = parts.next().unwrap_or("");
        let tail = parts.next().unwrap_or("");
        let candidates = [
            base_dir.join(tail),
            base_dir.join(package).join(tail),
            base_dir.join("..").join(package).join(tail),
            base_dir.join("..").join(tail),
        ];
        for candidate in &candidates {
            if candidate.exists() {
                return candidate.to_path_buf();
            }
        }
        return candidates[1].clone();
    }

    let path = PathBuf::from(cleaned);
    if path.is_absolute() {
        path
    } else {
        base_dir.join(path)
    }
}

/// Serialize a robot back to URDF text (Explorer > Export robot).
/// Round-trips through [`import_str`]: links, visuals/collision,
/// inertial, joints with origins/axes/limits all survive.
pub fn export_robot_urdf(robot: &Robot) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
    fn nums(values: &[f32]) -> String {
        values
            .iter()
            .map(|v| {
                if (v - v.round()).abs() < 1e-6 {
                    format!("{}", v.round() as i32)
                } else {
                    format!("{v:.6}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn origin_xml(indent: &str, origin: &Origin) -> String {
        format!(
            "{indent}<origin xyz=\"{}\" rpy=\"{}\"/>\n",
            nums(&origin.xyz),
            nums(&origin.rpy)
        )
    }
    fn geom_xml(indent: &str, geom: &Geom) -> String {
        match geom {
            Geom::Box { size } => format!("{indent}<box size=\"{}\"/>\n", nums(size)),
            Geom::Cylinder { radius, length } => {
                format!("{indent}<cylinder radius=\"{radius:.6}\" length=\"{length:.6}\"/>\n")
            }
            Geom::Capsule { radius, length } => {
                // URDF has no capsule primitive; export as cylinder.
                format!("{indent}<cylinder radius=\"{radius:.6}\" length=\"{length:.6}\"/>\n")
            }
            Geom::Sphere { radius } => {
                format!("{indent}<sphere radius=\"{radius:.6}\"/>\n")
            }
            Geom::Mesh { path, scale } => {
                format!(
                    "{indent}<mesh filename=\"{}\" scale=\"{}\"/>\n",
                    esc(path),
                    nums(scale)
                )
            }
        }
    }
    fn visual_xml(tag: &str, visual: &Visual) -> String {
        let mut out = format!("    <{tag}>\n");
        out.push_str(&origin_xml("      ", &visual.origin));
        out.push_str("      <geometry>\n");
        out.push_str(&geom_xml("        ", &visual.geom));
        out.push_str("      </geometry>\n");
        if let Some([r, g, b, a]) = visual.color {
            out.push_str("      <material name=\"engineer_material\">\n");
            out.push_str(&format!(
                "        <color rgba=\"{} {} {} {}\"/>\n",
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
                a as f32 / 255.0
            ));
            out.push_str("      </material>\n");
        }
        out.push_str(&format!("    </{tag}>\n"));
        out
    }

    let mut out = format!(
        "<?xml version=\"1.0\"?>\n<!-- Exported by Engineer from robot '{}'. -->\n<robot name=\"{}\">\n",
        esc(&robot.name),
        esc(&robot.name)
    );
    for link in &robot.links {
        out.push_str(&format!("  <link name=\"{}\">\n", esc(&link.name)));
        for visual in &link.visuals {
            out.push_str(&visual_xml("visual", visual));
        }
        if let Some(collision) = &link.collision {
            out.push_str(&visual_xml("collision", collision));
        }
        if let Some(inertial) = &link.inertial {
            out.push_str("    <inertial>\n");
            out.push_str(&origin_xml("      ", &inertial.origin));
            out.push_str(&format!("      <mass value=\"{:.6}\"/>\n", inertial.mass));
            let [ixx, ixy, ixz, iyy, iyz, izz] = inertial.inertia;
            out.push_str(&format!(
                "      <inertia ixx=\"{ixx:.6}\" ixy=\"{ixy:.6}\" ixz=\"{ixz:.6}\" iyy=\"{iyy:.6}\" iyz=\"{iyz:.6}\" izz=\"{izz:.6}\"/>\n"
            ));
            out.push_str("    </inertial>\n");
        }
        out.push_str("  </link>\n");
    }
    for joint in &robot.joints {
        out.push_str(&format!(
            "  <joint name=\"{}\" type=\"{}\">\n",
            esc(&joint.name),
            joint.kind.label()
        ));
        out.push_str(&format!(
            "    <parent link=\"{}\"/>\n    <child link=\"{}\"/>\n",
            esc(&joint.parent),
            esc(&joint.child)
        ));
        out.push_str(&origin_xml("    ", &joint.origin));
        out.push_str(&format!("    <axis xyz=\"{}\"/>\n", nums(&joint.axis)));
        if let Some(limit) = &joint.limit {
            out.push_str(&format!(
                "    <limit lower=\"{:.6}\" upper=\"{:.6}\" effort=\"{:.6}\" velocity=\"{:.6}\"/>\n",
                limit.lower, limit.upper, limit.effort, limit.velocity
            ));
        }
        if joint.damping != 0.0 || joint.friction != 0.0 {
            out.push_str(&format!(
                "    <dynamics damping=\"{:.6}\" friction=\"{:.6}\"/>\n",
                joint.damping, joint.friction
            ));
        }
        out.push_str("  </joint>\n");
    }
    out.push_str("</robot>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fk;

    const ARM: &str = r##"<?xml version="1.0"?>
<robot name="test_arm">
  <link name="base">
    <visual>
      <geometry><box size="0.2 0.2 0.1"/></geometry>
    </visual>
  </link>
  <link name="upper">
    <visual>
      <geometry><cylinder radius="0.05" length="0.5"/></geometry>
      <origin xyz="0 0 0.25"/>
    </visual>
    <collision>
      <geometry><cylinder radius="0.05" length="0.5"/></geometry>
    </collision>
  </link>
  <joint name="shoulder" type="revolute">
    <parent link="base"/>
    <child link="upper"/>
    <origin xyz="0 0 0.1"/>
    <axis xyz="0 0 1"/>
    <limit lower="-1.5" upper="1.5" effort="10" velocity="2"/>
  </joint>
</robot>"##;

    #[test]
    fn imports_links_joints_and_limits() {
        let report = import_str(ARM, Path::new("/tmp")).unwrap();
        let robot = &report.robot;
        assert_eq!(robot.name, "test_arm");
        assert_eq!(robot.links.len(), 2);
        assert_eq!(robot.joints.len(), 1);
        let joint = &robot.joints[0];
        assert_eq!(joint.kind, JointKind::Revolute);
        assert_eq!(joint.origin.xyz, [0.0, 0.0, 0.1]);
        let limit = joint.limit.expect("limit");
        assert_eq!((limit.lower, limit.upper), (-1.5, 1.5));
        assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    }

    #[test]
    fn imported_arm_drives_fk() {
        let report = import_str(ARM, Path::new("/tmp")).unwrap();
        let mut values = std::collections::HashMap::new();
        values.insert("shoulder".to_string(), std::f32::consts::FRAC_PI_2);
        let transforms = fk::compute(&report.robot, &values).unwrap();
        let upper = transforms["upper"].transform_point3(glam::Vec3::ZERO);
        assert!((upper - glam::Vec3::new(0.0, 0.0, 0.1)).length() < 1e-6);
    }

    #[test]
    fn a_joint_without_limit_element_has_no_limit() {
        let xml = r#"<robot name="r">
          <link name="a"/><link name="b"/>
          <joint name="j" type="continuous">
            <parent link="a"/><child link="b"/>
          </joint>
        </robot>"#;
        let report = import_str(xml, Path::new("/tmp")).unwrap();
        assert_eq!(report.robot.joints[0].limit, None);
    }

    #[test]
    fn missing_mesh_becomes_a_diagnostic_not_an_error() {
        let xml = r#"<robot name="r">
          <link name="a">
            <visual><geometry><mesh filename="meshes/nope.stl"/></geometry></visual>
          </link>
        </robot>"#;
        let report = import_str(xml, Path::new("/tmp/nope")).unwrap();
        assert!(report.diagnostics.iter().any(|d| d.contains("nope.stl")), "{:?}", report.diagnostics);
    }

    #[test]
    fn malformed_xml_is_a_parse_error() {
        assert!(matches!(import_str("<robot><link", Path::new("/tmp")), Err(ImportError::Parse(_))));
    }

    #[test]
    fn the_bundled_sample_arm_imports_cleanly() {
        let xml = include_str!("../../../examples/robots/sample_arm.urdf");
        let report = import_str(xml, Path::new("examples/robots")).unwrap();
        let robot = &report.robot;
        assert_eq!(robot.name, "sample_arm");
        assert_eq!(robot.links.len(), 5);
        assert_eq!(robot.movable_joints().len(), 3);
        assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);

        // Zero pose: tool sits on top of the stack.
        let transforms = fk::compute(robot, &std::collections::HashMap::new()).unwrap();
        let tool = transforms["tool_link"].transform_point3(glam::Vec3::ZERO);
        assert!(tool.z > 1.4, "tool height {}", tool.z);
        assert!(tool.x.abs() < 1e-5 && tool.y.abs() < 1e-5);

        // Pitching the elbow 90° swings the tool out to +X (rotation about +Y
        // takes +Z towards +X).
        let mut values = std::collections::HashMap::new();
        values.insert("elbow_pitch".to_string(), std::f32::consts::FRAC_PI_2);
        let transforms = fk::compute(robot, &values).unwrap();
        let tool = transforms["tool_link"].transform_point3(glam::Vec3::ZERO);
        assert!(tool.x > 1.0, "tool at {tool}");
        assert!(tool.y.abs() < 1e-4);
    }

    #[test]
    fn exported_urdf_round_trips_through_import() {
        let dir = std::env::temp_dir().join("engineer-export-test");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("roundtrip.urdf");
        std::fs::write(
            &source,
            r#"<robot name="rt">
  <link name="base">
    <visual><origin xyz="0 0 0.1"/><geometry><box size="0.2 0.3 0.4"/></geometry>
      <material name="red"><color rgba="1 0 0 1"/></material></visual>
    <collision><geometry><sphere radius="0.05"/></geometry></collision>
    <inertial><mass value="2"/><inertia ixx="0.1" ixy="0" ixz="0" iyy="0.2" iyz="0" izz="0.3"/></inertial>
  </link>
  <link name="tip"><visual><geometry><cylinder radius="0.02" length="0.5"/></geometry></visual></link>
  <joint name="j1" type="revolute">
    <parent link="base"/><child link="tip"/>
    <origin xyz="0 0 0.2" rpy="0 0 0.3"/><axis xyz="0 1 0"/>
    <limit lower="-1.5" upper="1.5" effort="10" velocity="2"/>
  </joint>
  <joint name="mount" type="fixed"><parent link="tip"/><child link="base"/></joint>
</robot>"#,
        )
        .unwrap();
        let robot = import_file(&source).expect("imports").robot;
        let exported = export_robot_urdf(&robot);
        let again = import_str(&exported, &dir).expect("exported URDF re-imports");
        assert_eq!(again.robot.name, "rt");
        assert_eq!(again.robot.links.len(), 2);
        assert_eq!(again.robot.joints.len(), 2);
        let j1 = again.robot.joint("j1").expect("j1 survives");
        assert_eq!(j1.parent, "base");
        assert_eq!(j1.child, "tip");
        assert!((j1.origin.xyz[2] - 0.2).abs() < 1e-6);
        let limit = j1.limit.expect("limit survives");
        assert!((limit.lower + 1.5).abs() < 1e-6 && (limit.upper - 1.5).abs() < 1e-6);
        assert_eq!(again.robot.link("base").unwrap().visuals.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn package_uris_resolve_against_the_urdf_dir() {
        let dir = std::env::temp_dir().join("engineer-pkg-test");
        let pkg_dir = dir.join("mypkg");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(pkg_dir.join("link.stl"), b"x").unwrap();

        // URDF in dir/, package in dir/mypkg/ → found via base_dir/package/tail.
        let resolved = resolve_mesh_path("package://mypkg/link.stl", &dir);
        assert!(resolved.exists(), "{}", resolved.display());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
