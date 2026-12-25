mod art;
mod audio;
mod capture;
mod figures;
mod preview;
mod preview_board;
mod relief;
mod winter;

use bevy::prelude::*;
use preview::BattleControls;
use std::{path::PathBuf, process::ExitCode};
use uoc_interface::{CommandHudPlugin, InterfacePlugin, ReadOnlyHud};
use uoc_rendering::{DiagnosticRenderingPlugin, RenderSpatialLayout, RenderingPlugin};
use uoc_runtime::{BattlePreview, RuntimePlugin};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut app = App::new();
    let capture_dir = std::env::var_os("UOC_CAPTURE_DIR");
    let plugins = DefaultPlugins.set(bevy::render::RenderPlugin {
        synchronous_pipeline_compilation: capture_dir.is_some(),
        ..default()
    });
    app.add_plugins((plugins, MeshPickingPlugin));
    let (runtime, layout) = match args.as_slice() {
        [] => (RuntimePlugin::default(), None),
        [mode, directory] if mode == "--battle" => {
            let mut battle = BattlePreview::load(&PathBuf::from(directory))?;
            let relief = relief::Relief::load(&mut battle)?;
            preview_board::install_ground(app.world_mut(), &battle)?;
            let source =
                art::installed::Installed::open(&battle.map_root, &PathBuf::from(directory))?;
            figures::install(&mut app, battle.viewer, &battle.own_model_tags, &[&source])?;
            if let Some(skin) = winter::Winter::load(app.world_mut(), &battle)? {
                app.insert_resource(art::BoardSkin(Box::new(skin)));
            }
            let layout = RenderSpatialLayout::from_positions(battle.positions)?;
            (
                battle.runtime,
                Some((layout, battle.terrain_by_hex, relief)),
            )
        }
        _ => return Err("usage: uoc-game [--battle SCENARIO_DIRECTORY]".into()),
    };
    app.add_plugins((
        runtime,
        RenderingPlugin,
        DiagnosticRenderingPlugin,
        InterfacePlugin,
        CommandHudPlugin,
    ));
    if let Some((layout, terrain, relief)) = layout {
        if let Some(dir) = capture_dir {
            std::fs::create_dir_all(&dir)?;
            app.insert_resource(capture::Capture(dir.into()))
                .add_systems(
                    Update,
                    capture::run.after(uoc_presentation::BridgeStage::Animate),
                );
        }
        app.insert_resource(ClearColor(Color::srgb(0.055, 0.085, 0.105)));
        app.insert_resource(layout)
            .insert_resource(relief)
            .insert_resource(preview_board::BoardSurface(terrain))
            .insert_resource(ReadOnlyHud)
            .add_plugins((preview_board::PreviewBoard, BattleControls));
        println!(
            "Left-click a friendly unit, right-click a visible cell, then press Enter to move."
        );
    }
    audio::install(&mut app)?;
    app.run();
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Could not open the local map preview ({error})");
            ExitCode::FAILURE
        }
    }
}
