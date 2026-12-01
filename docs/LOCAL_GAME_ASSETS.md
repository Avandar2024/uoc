# Local game package copy

The user supplied an installed Unity of Command 2 copy. Its `_packages` tree,
`packages.yml`, third-party license PDF and frozen application license are copied
under `local-game-assets/` and tracked with Git LFS at the user's request.
They are not part of this scaffold's MIT/Apache-2.0 license. The original game
and its assets may have separate rights; the copied third-party notices do not
establish a license to redistribute the game assets. No remote upload is implied.

The source installation is at `/home/jyr/Games/Unity of Command 2`.
The local copy includes package data, artwork, configuration, localization and
shaders, including `lib/engine/gl/shaders` under `engine/shaders`. It does not
include the game executable or its Python runtime. No loader
or Bevy asset integration is implied by the copy. Scenario import, format
validation, safe visibility projection and rendering integration remain separate
work. Do not execute extracted or decompiled game code.

See [ASSET_STORAGE_ASSESSMENT.md](ASSET_STORAGE_ASSESSMENT.md) for measured
sizes, duplicate content and a lossless compression trial.
The optional ignored `generated-game-assets/` directory contains validated
WebP derivatives and a path manifest; it does not replace the source package.
