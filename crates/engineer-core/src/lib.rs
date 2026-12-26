//! Engineer core: the domain model and design tokens.
//!
//! This crate must not depend on Bevy or egui. The desktop application, and
//! later the CLI and MCP server, all read the same types from here.

pub mod color;
pub mod fk;
pub mod ik;
pub mod mesh;
pub mod project;
pub mod raycast;
pub mod robot;
pub mod theme;
pub mod timeline;
pub mod urdf;

pub use color::{Rgba, best_text_on, contrast_ratio, ensure_contrast};
pub use fk::{FkError, bounding_sphere, compute as forward_kinematics};
pub use ik::{IkConfig, IkError, IkResult, solve_position as solve_ik_position};
pub use mesh::{MeshData, MeshError, load_mesh, load_mesh_bytes};
pub use project::{Appearance, Project, ProjectError, SCHEMA_VERSION};
pub use raycast::{PickHit, pick_link};
pub use robot::{
    Geom, Inertial, Joint, JointKind, JointLimit, Link, Origin, Robot, Visual,
};
pub use theme::{
    DEFAULT_ACCENT_HEX, MonochromeIntensity, SHAPE_CONTRAST_MIN, TEXT_CONTRAST_MIN, ThemeMode,
    ThemeTokens, resolve_mode,
};
pub use timeline::{Keyframe, Timeline};
pub use urdf::{ImportError, ImportReport, import_file as import_urdf_file, import_str as import_urdf_str};
