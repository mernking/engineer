//! Engineer desktop application entry point.

use bevy::prelude::*;
use engineer_desktop::app::DesktopPlugin;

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
            DesktopPlugin,
        ))
        .insert_resource(ClearColor(bevy::prelude::Color::BLACK))
        .run();
}