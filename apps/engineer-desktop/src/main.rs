//! Engineer desktop application entry point.

use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use engineer_desktop::app::{AppState, DesktopPlugin};

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Engineer".to_string(),
                    resolution: (1280, 720).into(),
                    ..default()
                }),
                ..default()
            }),
            EguiPlugin::default(),
            DesktopPlugin,
        ))
        .insert_resource(ClearColor(bevy::prelude::Color::BLACK))
        .run();
}