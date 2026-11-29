//! Persistence for layout state and project files.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use engineer_core::{Project, ProjectError};
use engineer_ui::LayoutState;

const APP_NAME: &str = "Engineer";
const LAYOUT_FILE: &str = "layout.json";

/// Get the project directory for config/storage.
fn project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("org", "engineer", APP_NAME)
}

/// Load the layout state from disk.
pub fn load_layout() -> LayoutState {
    let path = layout_path();
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(state) = serde_json::from_slice::<LayoutState>(&bytes) {
            return state.clamp();
        }
    }
    LayoutState::default().clamp()
}

/// Save the layout state to disk.
pub fn save_layout(state: &LayoutState) {
    if let Some(dirs) = project_dirs() {
        let config_dir = dirs.config_dir();
        if std::fs::create_dir_all(config_dir).is_ok() {
            let path = config_dir.join(LAYOUT_FILE);
            if let Ok(json) = serde_json::to_string_pretty(state) {
                let _ = std::fs::write(path, json);
            }
        }
    }
}

/// Get the path to the layout file.
fn layout_path() -> PathBuf {
    project_dirs()
        .map(|dirs| dirs.config_dir().join(LAYOUT_FILE))
        .unwrap_or_else(|| PathBuf::from(LAYOUT_FILE))
}

/// Save a project to a file.
pub fn save_project(project: &Project, path: &Path) -> Result<(), std::io::Error> {
    let json = project.to_json().map_err(|e| std::io::Error::other(e))?;
    std::fs::write(path, json)
}

/// Load a project from a file.
pub fn load_project(path: &Path) -> Result<Project, ProjectError> {
    let text = std::fs::read_to_string(path)?;
    Project::from_json(&text)
}

/// Get the default projects directory.
pub fn default_projects_dir() -> PathBuf {
    project_dirs()
        .map(|dirs| dirs.data_dir().join("projects"))
        .unwrap_or_else(|| PathBuf::from("projects"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engineer_core::Project;

    #[test]
    fn layout_round_trips() {
        let state = LayoutState::default().clamp();
        let json = serde_json::to_string(&state).unwrap();
        let back: LayoutState = serde_json::from_str(&json).unwrap();
        assert_eq!(state, back);
    }

    #[test]
    fn project_save_load_round_trips() {
        let project = Project::new_empty("test");
        let temp_dir = std::env::temp_dir();
        let path = temp_dir.join("test_project.json");
        
        save_project(&project, &path).unwrap();
        let loaded = load_project(&path).unwrap();
        assert_eq!(project, loaded);
        
        let _ = std::fs::remove_file(path);
    }
}