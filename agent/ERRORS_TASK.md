# Error boundary task

Read `docs/ERROR_ARCHITECTURE.md` and follow `AGENTS.md` plus the applicable milestone. Keep crate-specific typed errors and source chains; distinguish rule rejection from internal invariant failure. Do not add dependency edges just to reuse an error type, and never leak privileged diagnostics to UI or AI. Normal route absence/search exhaustion must remain typed results, not generic exceptions.

Acceptance: error contract checks, source-chain/redaction tests, and atomic error-path tests pass where available. Record the exact commands run.
