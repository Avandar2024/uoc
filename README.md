# UOC Engine

A source-informed Rust scaffold for a hex-based wargame engine. The repository focuses on typed boundaries, reversible simulation transactions, faction-safe observations, and a Bevy presentation bridge. It is **not yet a playable game** and can evolve its own [gameplay rules](docs/SIMULATION_RULES.md) independently of the reference game.

## Project status

Implemented infrastructure includes typed action APIs for the legacy 63-action inventory, a private simulation authority boundary, validated scenario/map structure, faction-filtered observations, reversible action-record bookkeeping, selected phase transitions, and a view-only Bevy bridge.

The terminal supports selected installed scenarios, battle commands, campaign progression and local journal replay. The opt-in battle model includes movement, combat, supply and sight updates. The Bevy client and general checkpoint restore remain incomplete. The [action status](docs/LEGACY_FEATURE_MATRIX.md#current-implementation-status) distinguishes partial implementations from unconditional stubs. See [open rule questions](docs/RULE_QUESTIONS.md) for historical uncertainties.

## Documentation

See the [documentation guide](docs/README.md) for separate reading paths for project users and coding agents, plus an index of design and evidence references.

## Start here

- [Architecture and crate boundaries](docs/ARCHITECTURE.md)
- [Source evidence and confidence](docs/SOURCE_EVIDENCE.md)
- [Typed API and action contracts](docs/ACTION_CONTRACTS.md) · [action inventory](docs/action_inventory.csv)
- [Rules still requiring verification](docs/RULE_QUESTIONS.md)
- [Development and test workflow](docs/TESTING_AND_PROGRESS.md)
- [Local licensed game assets](docs/LOCAL_GAME_ASSETS.md)

For contributors and coding agents, read [`AGENTS.md`](AGENTS.md) before making changes. It contains mandatory boundary, evidence, and verification requirements.

## Build and test

Use the repository's locked development environment through `./scripts/dev` on x86-64 Linux:

```sh
./scripts/dev cargo check --workspace --locked
./scripts/dev python3 -u scripts/test_progress.py --mode static
./scripts/dev python3 -u scripts/test_progress.py --mode quick --heartbeat 5
./scripts/dev python3 -u scripts/test_progress.py --mode full --heartbeat 10
```

The test runner reports progress and bounds each command. See [testing guide](docs/TESTING_AND_PROGRESS.md) for modes, timeouts, and focused workflows. Additional shells/workflows are documented in [Verus verification](docs/VERUS.md) and [Cranelift builds](docs/TESTING_AND_PROGRESS.md).

The development wrapper uses the locked default flake and caches its generated environment under ignored `target/nix-dev/`. If Nix initialization is blocked by cache or daemon permissions, run `./scripts/dev cargo --version` once in a normal host terminal, then retry. Do not hand-select Nix store paths or write machine-specific pkg-config files.

## Design constraints

- `uoc-simulation` is the sole owner of mutable live battle state; UI and planning consume sanitized observations, not `GameState`.
- Commands are typed and dispatched through the action API. Rejection must not mutate state; successful deltas support exact undo.
- Numerical and graph code belongs behind the project-owned typed interfaces. `petgraph` is prohibited.
- Decompiled material is evidence, not authoritative source; mark unresolved claims about legacy behavior as unverified.
- Game assets stay outside Git and retain their original licenses. Do not execute extracted game code.

## Scope and provenance

This scaffold derives structural evidence from a user-provided decompiled archive. The archive is not redistributed here. Source claims, caveats, and paths are tracked in [source evidence](docs/SOURCE_EVIDENCE.md) and [source audit](docs/source_audit.csv). No game assets or third-party code are implied to be redistributable.
