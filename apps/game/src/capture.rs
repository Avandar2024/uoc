//! Explicit local GPU acceptance run. Only inspect the current visible frame.
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use std::path::PathBuf;
use uoc_presentation::VisibleFrame;
use uoc_rendering::RenderSpatialLayout;

#[derive(Resource)]
pub struct Capture(pub PathBuf);

pub fn run(
    mut commands: Commands,
    output: Res<Capture>,
    frame: Res<VisibleFrame>,
    layout: Res<RenderSpatialLayout>,
    relief: Res<uoc_rendering::relief::Relief>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    mut count: Local<u32>,
) {
    let Some(scope) = frame.scope() else { return };
    *count += 1;
    if *count == 90 {
        let Some(peak) = scope
            .visible_hexes()
            .iter()
            .filter_map(|&id| layout.position(id))
            .max_by(|a, b| a.y.total_cmp(&b.y))
        else {
            return;
        };
        **camera =
            Transform::from_translation(peak + Vec3::new(2.5, 2.4, 4.)).looking_at(peak, Vec3::Y);
    }
    if *count == 165 {
        let Some(at) = scope
            .visible_hexes()
            .iter()
            .filter_map(|&id| Some((layout.position(id)?, relief.range(id)?)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
        else {
            return;
        };
        **camera =
            Transform::from_translation(at + Vec3::new(-1.6, 1.35, 2.5)).looking_at(at, Vec3::Y);
    }
    let name = match *count {
        65 => "overview.png",
        145 => "relief.png",
        210 => "slope.png",
        _ => return,
    };
    {
        let mut request = commands.spawn(Screenshot::primary_window());
        request.observe(save_to_disk(output.0.join(name)));
        if *count == 210 {
            request.observe(
                |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                },
            );
        }
    }
}
