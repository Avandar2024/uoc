use bevy::prelude::*;
use uoc_interface::{CommandHudPlugin, InterfacePlugin};
use uoc_rendering::{DiagnosticRenderingPlugin, RenderingPlugin};
use uoc_runtime::RuntimePlugin;

fn main() {
    // Diagnostic primitives only; no terrain layout / authoritative scenario loaded.
    App::new()
        .add_plugins((DefaultPlugins, MeshPickingPlugin))
        .add_plugins((
            RuntimePlugin::default(),
            RenderingPlugin,
            DiagnosticRenderingPlugin,
            InterfacePlugin,
            CommandHudPlugin,
        ))
        .run();
}
