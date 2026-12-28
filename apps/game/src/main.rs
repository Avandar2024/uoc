mod audio;
mod capture;
mod preview;
mod scene;

use bevy::prelude::*;
use preview::BattleControls;
use std::{path::PathBuf, process::ExitCode};
use uoc_interface::{CommandHudPlugin, InterfacePlugin, ReadOnlyHud};
use uoc_rendering::{DiagnosticRenderingPlugin, RenderingPlugin};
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
    if let [mode, directory] = args.as_slice()
        && mode == "--campaign"
    {
        let source = std::env::var_os("UOC_SOURCE_ROOT").ok_or("missing UOC_SOURCE_ROOT")?;
        uoc_rendering::campaign::install(
            &mut app,
            &PathBuf::from(source),
            &PathBuf::from(directory),
        )?;
        app.run();
        return Ok(());
    }
    let (runtime, show_board) = match args.as_slice() {
        [] => (RuntimePlugin::default(), false),
        [mode, directory] if mode == "--battle" => {
            let path = PathBuf::from(directory);
            let battle = BattlePreview::load(&path)?;
            (scene::install(&mut app, battle, &path)?, true)
        }
        _ => {
            return Err(
                "usage: uoc-game [--battle SCENARIO_DIRECTORY | --campaign CAMPAIGN_DIRECTORY]"
                    .into(),
            );
        }
    };
    app.add_plugins((
        runtime,
        RenderingPlugin,
        DiagnosticRenderingPlugin,
        InterfacePlugin,
        CommandHudPlugin,
    ));
    if show_board {
        if let Some(dir) = capture_dir {
            std::fs::create_dir_all(&dir)?;
            app.insert_resource(capture::Capture(dir.into()))
                .add_systems(
                    Update,
                    capture::run.after(uoc_presentation::BridgeStage::Animate),
                );
        }
        app.insert_resource(ClearColor(Color::srgb(0.055, 0.085, 0.105)));
        app.insert_resource(ReadOnlyHud).add_plugins(BattleControls);
        println!(
            "Left-click a friendly unit, right-click a visible cell, then press Enter to move."
        );
    }
    audio::install(&mut app)?;
    app.run();
    Ok(())
}

#[global_allocator]
static GLOBAL_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Could not open the local map preview ({error})");
            ExitCode::FAILURE
        }
    }
}
