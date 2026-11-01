use bevy::prelude::*;
use uoc_editor::EditorPlugin;
use uoc_interface::InterfacePlugin;
use uoc_rendering::RenderingPlugin;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins((RenderingPlugin, InterfacePlugin, EditorPlugin))
        .run();
}
