# Persistence task

Before save/replay changes, read `docs/PERSISTENCE_ARCHITECTURE.md` and follow `AGENTS.md` plus the applicable milestone. Only authoritative Simulation may mint committed checkpoint data; journal records derive from committed transitions. Preserve scenario/ruleset fingerprints, RNG, and fog. Never serialize `GameState` directly with serde. Keep versioned wire formats explicit, use SQLite + CBOR + zstd + BLAKE3 as designed, and fail visibly for unimplemented operations.

Acceptance: persistence contract checks plus exact checkpoint roundtrip, replay, corruption, and transaction tests as applicable. Report actual results.
