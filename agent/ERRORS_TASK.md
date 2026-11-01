# Agent task: implement error plumbing without weakening capability boundaries

1. Read `AGENTS.md`, `docs/TYPE_BOUNDARIES.md` and `docs/ERROR_ARCHITECTURE.md`.
2. Do not add dependencies across crates solely to reuse an error type.
3. Preserve `Result<_, SpecificError>` at each API; convert using `#[from]` only
   along declared dependency edges; preserve std::error::Error::source.
4. Do not export `SimulationError`, internal `StatePatch`, or `GameState`
   into UI, AI, or rendering modules.
5. Do not turn `NotImplemented` branches into dummy success just to pass CI.
6. Maintain transactional guarantees on every new failure path.
7. Expand tests for source chains, static negative tests, explicit UI sanitization.
8. Run validation commands from `docs/ERROR_ARCHITECTURE.md` and record results.
9. Do not implement movement, combat, logistics, planning or numerical kernels.

Acceptance: core API types compile; rule rejection and internal invariant errors
have distinct public UI codes; no forbidden crate edge; every `error.rs`
implements std::error::Error; algorithms remain intentionally unimplemented.
