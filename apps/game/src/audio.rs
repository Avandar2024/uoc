//! Optional local preview playback. No game events or simulated state.
use bevy::prelude::*;
#[cfg(unix)]
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("UOC_AUDIO must name an Opus or WAV file under UOC_SOURCE_ROOT")]
    InvalidPath,
    #[error("could not resolve local audio")]
    File(#[source] std::io::Error),
    #[error("could not start mpv for local audio")]
    Player(#[source] std::io::Error),
}

#[derive(Resource)]
struct Playback {
    child: Child,
    #[cfg(unix)]
    control: UnixStream,
}

fn resolve(root: &Path, relative: &Path) -> Result<PathBuf, AudioError> {
    if relative.is_absolute() {
        return Err(AudioError::InvalidPath);
    }
    let root = root.canonicalize().map_err(AudioError::File)?;
    let file = root
        .join(relative)
        .canonicalize()
        .map_err(AudioError::File)?;
    if !file.starts_with(root)
        || !file.is_file()
        || !file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("opus") || ext.eq_ignore_ascii_case("wav"))
    {
        return Err(AudioError::InvalidPath);
    }
    Ok(file)
}

pub fn install(app: &mut App) -> Result<(), AudioError> {
    let Some(relative) = std::env::var_os("UOC_AUDIO") else {
        return Ok(());
    };
    let root = std::env::var_os("UOC_SOURCE_ROOT").ok_or(AudioError::InvalidPath)?;
    let file = resolve(Path::new(&root), Path::new(&relative))?;
    let mut player = Command::new("mpv");
    #[cfg(unix)]
    let control = {
        // Private socket pair, no public IPC endpoint or temporary socket file.
        let (control, input) = UnixStream::pair().map_err(AudioError::Player)?;
        control.set_nonblocking(true).map_err(AudioError::Player)?;
        player
            .arg("--input-ipc-client=fd://0")
            .stdin(Stdio::from(std::os::fd::OwnedFd::from(input)));
        control
    };
    #[cfg(not(unix))]
    player.stdin(Stdio::null());
    let child = player
        .args([
            "--no-config",
            "--no-video",
            "--msg-level=all=error",
            "--input-terminal=no",
            "--no-ytdl",
            "--audio-display=no",
            "--",
        ])
        .arg(file)
        .spawn()
        .map_err(AudioError::Player)?;
    app.insert_resource(Playback {
        child,
        #[cfg(unix)]
        control,
    })
    .add_systems(
        Update,
        update
            .in_set(uoc_presentation::BridgeStage::CollectInput)
            .run_if(resource_exists::<Playback>),
    );
    #[cfg(unix)]
    println!("Audio: K pause/resume, M mute, -/= volume, L loop.");
    Ok(())
}

fn update(mut commands: Commands, mut player: ResMut<Playback>, keys: Res<ButtonInput<KeyCode>>) {
    match player.child.try_wait() {
        Ok(None) => (),
        Ok(Some(status)) => {
            if !status.success() {
                warn!("Local playback failed ({status})");
            }
            commands.remove_resource::<Playback>();
            return;
        }
        Err(error) => {
            warn!("Local audio process unavailable ({error})");
            commands.remove_resource::<Playback>();
            return;
        }
    }
    #[cfg(unix)]
    if let Err(error) = controls(&mut player.control, &keys) {
        warn!("Local playback controls disconnected ({error})");
        commands.remove_resource::<Playback>();
    }
}

#[cfg(unix)]
fn controls(socket: &mut UnixStream, keys: &ButtonInput<KeyCode>) -> std::io::Result<()> {
    // Discard mpv event notifications without blocking the frame.
    let mut events = [0; 4096];
    match socket.read(&mut events) {
        Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => return Err(e),
        _ => {}
    }
    write_controls(socket, keys)
}

#[cfg(unix)]
fn write_controls(socket: &mut impl Write, keys: &ButtonInput<KeyCode>) -> std::io::Result<()> {
    for (key, command) in [
        (KeyCode::KeyK, "cycle pause\n"),
        (KeyCode::KeyM, "cycle mute\n"),
        (KeyCode::Minus, "add volume -5\n"),
        (KeyCode::Equal, "add volume 5\n"),
        (KeyCode::KeyL, "cycle-values loop-file inf no\n"),
    ] {
        if keys.just_pressed(key) {
            socket.write_all(command.as_bytes())?;
        }
    }
    Ok(())
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Ok(Some(_)) = self.child.try_wait() {
            return;
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn rejects_absolute_and_non_audio_paths() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(matches!(resolve(root, root), Err(AudioError::InvalidPath)));
    assert!(matches!(
        resolve(root, Path::new("Cargo.toml")),
        Err(AudioError::InvalidPath)
    ));
}

#[cfg(all(test, unix))]
#[test]
fn key_edges_send_only_selected_controls() {
    let mut bytes = Vec::new();
    let mut keys = ButtonInput::default();
    keys.press(KeyCode::KeyK);
    keys.press(KeyCode::KeyL);
    write_controls(&mut bytes, &keys).unwrap();
    keys.clear();
    write_controls(&mut bytes, &keys).unwrap();
    assert_eq!(bytes, b"cycle pause\ncycle-values loop-file inf no\n");
}
