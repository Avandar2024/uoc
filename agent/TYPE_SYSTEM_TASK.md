# Type and capability boundary task

Read `docs/TYPE_BOUNDARIES.md` and follow `AGENTS.md` plus the applicable `agent/tasks.yaml` milestone. Keep planning/presentation free of simulation dependencies; keep authority, command issuance, validation, preparation, and state mutation private to the intended trusted boundary. Do not expose simulation state or capabilities through viewer/UI/AI APIs, add actor identity to untrusted intents, or widen private patch/undo APIs to fix callers.

Acceptance: applicable architecture checks, rustdoc compile-fail boundary examples, atomic rejection, and sanitized UI errors pass. Report checks actually run; static checks do not prove Rust compilation.
