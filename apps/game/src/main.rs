use bevy::prelude::*;
use uoc_interface::InterfacePlugin;
use uoc_rendering::{DiagnosticRenderingPlugin, RenderingPlugin};
use uoc_runtime::RuntimePlugin;

fn main() {
    // Diagnostic primitives only; no terrain layout / authoritative scenario loaded.
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins((
            RuntimePlugin::default(),
            RenderingPlugin,
            DiagnosticRenderingPlugin,
            InterfacePlugin,
        ))
        .run();
}
