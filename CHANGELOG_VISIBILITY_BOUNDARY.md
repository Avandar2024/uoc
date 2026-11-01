# Visibility dependency boundary repair (v0.9.1)

- Rendering must not declare or import `uoc-observation`. A prior suggestion to add this dependency was incorrect.
- `VisibleFrame::scope()` returns a borrowed, read-only `VisibleScope` containing viewer, revision and visible hex IDs only.
- `VisibleFrame::current()` is now `pub(crate)` for projection internals; UI/Rendering use `scope()`.
- `OverlayRegistry::set(&VisibleFrame, ...)` rejects absence of visibility and clears overlays.
- Moved observation-bearing rendering tests into the `uoc-game` integration/composition layer (test-only dependencies), preserving the architecture.
- The `uoc-rendering` Cargo manifest remains free of `uoc-observation`.
- Run `python3 -u scripts/test_progress.py --mode quick`, `cargo check --workspace`, `cargo test --workspace`.

- Included the previous v0.9 fix for the unattached Rustdoc `compile_fail` block in `simulation/checkpoint.rs`.
- The quick test plan now includes `uoc-game`, so the composition-layer integration tests still run.
