# Local game assets

Game assets stay outside Git. For tests requiring game data, point
`UOC_SOURCE_ROOT` at a licensed installation containing `_packages/` and
`packages.yml`. For example, run
`UOC_SOURCE_ROOT="/path/to/game" ./scripts/dev python3 -u scripts/test_progress.py --mode control --heartbeat 5`
after preparing the required [Parquet derivatives](ASSET_STORAGE_ASSESSMENT.md).

Without an override, `scripts/dev` checks `$HOME/Games/Unity of Command 2`
for `_packages/` and otherwise uses the ignored `local-game-assets/` copy.
The installation stores shaders in `lib/engine/gl/shaders/`. The existing
local copy stores them in `engine/shaders/`.

Original assets retain their own licensing terms. Third-party notices do
not establish redistribution rights. Do not execute extracted game code.

See [ASSET_STORAGE_ASSESSMENT.md](ASSET_STORAGE_ASSESSMENT.md) for measured
sizes, duplicate content and a lossless compression trial.
The optional ignored `generated-game-assets/` directory contains validated
WebP derivatives and a path manifest; it does not replace the source package.
