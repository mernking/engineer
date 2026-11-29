//! Engineer core: the domain model and design tokens.
//!
//! This crate must not depend on Bevy or egui. The desktop application, and
//! later the CLI and MCP server, all read the same types from here.

pub mod color;
pub mod project;
pub mod theme;

pub use color::{Rgba, best_text_on, contrast_ratio, ensure_contrast};
pub use project::{Appearance, Project, ProjectError, SCHEMA_VERSION};
pub use theme::{
    DEFAULT_ACCENT_HEX, SHAPE_CONTRAST_MIN, TEXT_CONTRAST_MIN, ThemeMode, ThemeTokens,
    resolve_mode,
};
