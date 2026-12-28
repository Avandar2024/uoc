use bevy::prelude::*;
use uoc_editor::EditorPlugin;
use uoc_interface::InterfacePlugin;
use uoc_rendering::RenderingPlugin;

#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins((RenderingPlugin, InterfacePlugin, EditorPlugin))
        .run();
}
