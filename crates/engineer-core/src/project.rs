//! The project document: what gets saved to disk and reopened.
//!
//! The schema is versioned from the first commit. New sections (robots, world
//! objects) are added with `#[serde(default)]` in later milestones so that a
//! file written today keeps opening tomorrow.

use serde::{Deserialize, Serialize};

use crate::robot::Robot;
use crate::theme::{DEFAULT_ACCENT_HEX, MonochromeIntensity, ThemeMode};
use crate::timeline::Timeline;

/// Bumped only for a breaking change to the document.
pub const SCHEMA_VERSION: u32 = 1;

/// Appearance choices that travel with a project.
///
/// These mirror the application settings, but a project does not apply them
/// unless the user asks it to; see `docs/note.md` §6.3.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appearance {
    pub mode: ThemeMode,
    /// `#rrggbb`. Stored as text so the file stays readable and diffable.
    pub accent_hex: String,
    #[serde(default)]
    pub intensity: MonochromeIntensity,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: ThemeMode::Dark,
            accent_hex: DEFAULT_ACCENT_HEX.to_string(),
            intensity: MonochromeIntensity::Standard,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    pub appearance: Appearance,
    /// Robots in the world. Defaulted so projects saved before M15 load.
    #[serde(default)]
    pub robots: Vec<Robot>,
    /// Joint animation keyframes. Defaulted for pre-M16 projects.
    #[serde(default)]
    pub timeline: Timeline,
}

#[derive(Debug)]
pub enum ProjectError {
    /// The text was not valid project JSON.
    Parse(serde_json::Error),
    /// An I/O error occurred.
    Io(std::io::Error),
    /// The file was written by a newer Engineer.
    UnsupportedVersion(u32),
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectError::Parse(e) => write!(f, "not a valid project file: {e}"),
            ProjectError::Io(e) => write!(f, "I/O error: {e}"),
            ProjectError::UnsupportedVersion(v) => write!(
                f,
                "project uses schema version {v}, but this build understands {SCHEMA_VERSION}"
            ),
        }
    }
}

impl std::error::Error for ProjectError {}

impl From<serde_json::Error> for ProjectError {
    fn from(e: serde_json::Error) -> Self {
        ProjectError::Parse(e)
    }
}

impl From<std::io::Error> for ProjectError {
    fn from(e: std::io::Error) -> Self {
        ProjectError::Io(e)
    }
}

impl Project {
    /// A new, empty project. The application starts in this state.
    pub fn new_empty(name: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: name.into(),
            appearance: Appearance::default(),
            robots: Vec::new(),
            timeline: Timeline::default(),
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(text: &str) -> Result<Self, ProjectError> {
        // Read the version before deserializing the body, so an older build
        // reports "too new" instead of a confusing field-level error.
        let value: serde_json::Value = serde_json::from_str(text)?;
        let version = value
            .get("schema_version")
            .and_then(|v| v.as_u64())
            .unwrap_or(SCHEMA_VERSION as u64);
        if version > SCHEMA_VERSION as u64 {
            return Err(ProjectError::UnsupportedVersion(version as u32));
        }
        Ok(serde_json::from_value(value)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_project_round_trips() {
        let project = Project::new_empty("untitled");
        let json = project.to_json().expect("serializes");
        let back = Project::from_json(&json).expect("deserializes");
        assert_eq!(project, back);
    }

    #[test]
    fn new_projects_carry_the_current_schema_version() {
        assert_eq!(Project::new_empty("x").schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn a_newer_schema_is_refused_with_the_version() {
        let json = r##"{"schema_version": 2, "name": "future", "appearance": {"mode": "dark", "accent_hex": "#3b82f6"}}"##;
        match Project::from_json(json) {
            Err(ProjectError::UnsupportedVersion(2)) => {}
            other => panic!("expected UnsupportedVersion(2), got {other:?}"),
        }
    }

    #[test]
    fn malformed_json_is_reported_as_a_parse_error() {
        assert!(matches!(Project::from_json("{ nope"), Err(ProjectError::Parse(_))));
    }

    #[test]
    fn appearance_defaults_to_dark_with_the_default_accent() {
        let appearance = Appearance::default();
        assert_eq!(appearance.mode, ThemeMode::Dark);
        assert_eq!(appearance.accent_hex, DEFAULT_ACCENT_HEX);
    }

    #[test]
    fn the_saved_json_is_readable() {
        let json = Project::new_empty("arm").to_json().unwrap();
        assert!(json.contains("\"schema_version\": 1"));
        assert!(json.contains("\"name\": \"arm\""));
    }

    #[test]
    fn projects_saved_before_robots_existed_still_load() {
        let legacy = r##"{"schema_version": 1, "name": "old", "appearance": {"mode": "light", "accent_hex": "#22c55e"}}"##;
        let project = Project::from_json(legacy).expect("legacy project loads");
        assert!(project.robots.is_empty());
        assert_eq!(project.appearance.accent_hex, "#22c55e");
    }

    #[test]
    fn a_project_with_a_robot_round_trips() {
        use crate::robot::{Geom, Link, Visual};
        let mut project = Project::new_empty("with robot");
        project.robots.push(Robot {
            name: "arm".into(),
            links: vec![Link {
                name: "base".into(),
                visuals: vec![Visual::new(Geom::Box { size: [1.0, 1.0, 1.0] })],
                collision: None,
                inertial: None,
            }],
            joints: vec![],
        });
        let json = project.to_json().unwrap();
        let back = Project::from_json(&json).unwrap();
        assert_eq!(project, back);
    }
}
