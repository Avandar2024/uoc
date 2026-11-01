# v0.5 — typed error contracts

- Declared `thiserror` in Workspace; all 15 crates define their own error module.
- Moved preexisting error types into `error.rs` while preserving historical import paths.
- Defined class distinctions for user rejections, revision conflicts, internal patch failures,
  incomplete source-informed rule ports, invalid external data and operational I/O.
- Explicit `#[from]` conversions follow dependency edges only, with source preservation.
- Fixed the previous runtime bug: `InvalidPatch` now reports sanitized `InternalFailure`
  rather than incorrectly claiming the player submitted an invalid action.
- Added negative checks for error messages leaking to UI, and error-chain unit tests.
- Added `docs/ERROR_ARCHITECTURE.md` and `agent/ERRORS_TASK.md`.

Not implemented: scenario codec, pathfinding, supply, combat, AI and renderer.
Rust compilation is not claimed without executing `cargo check`.
