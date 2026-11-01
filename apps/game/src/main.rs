use bevy::prelude::*;
use uoc_interface::InterfacePlugin;
use uoc_runtime::RuntimePlugin;
use uoc_rendering::{RenderingPlugin, DiagnosticRenderingPlugin};

fn main() {
    // Diagnostic primitives only; no terrain layout / authoritative scenario loaded.
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins((RuntimePlugin::default(), RenderingPlugin, DiagnosticRenderingPlugin, InterfacePlugin))
        .run();
}
