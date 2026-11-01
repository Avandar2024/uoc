# AI behavior framework v1.0

Source material: uploaded decompiled Unity of Command 2 code (AI, missions, playbooks, evaluation, routers).

- Replaced shallow five-file `planning` with typed source-mapped mission catalogue (23 registered entries, source paths and confidence notes).
- Added per-mission documented legacy run-once/reinitialization flags, explicitly unimplemented handlers in six logical groups; does not guess rules or return false negatives.
- Added ordered `MissionPipeline` and `MissionConfig` play-level filtering, with explicit run-once invalidation policy.
- Added `AiCoordinator` state machine: one pending proposal, actual commit feedback correlation, revision barrier, postcondition checks, interruption/rejection and turn completion.
- Added `FutureOverlay` hypothesis type, explicit action pre/skip/post guards, reserve-before and reserve-after markers.
- Added filtered `BoardQuery`, cache invalidation tags, evaluation/Playbook/router contracts. No petgraph, no Bevy dependency in planning.
- Added optional private Runtime request/feedback protocol (`ai-support`), intentionally not yet wired into the live ECS schedule.
- Added source mapping, agent task contract, static AI contract checker, AI focused test mode with live progress/heartbeats.
- **Still unimplemented:** all legacy mission heuristics, target evaluation, attack probabilities, special route costs, path search, real AI config parsing, and runtime AI seat scheduling.
- Tests: runtime in this environment lacks Cargo; Rust compile/test not asserted.
- `PlannedStep` now defaults to `GuardProvenance::Unverified`, and `Plan::validate_shape` rejects it until source-reviewed. This prevents accidental unconditional execution when callback metadata is missing.
- Source registration metadata includes legacy `_RUN_IT_ONCE`, `_INIT_RUN_DATA_ON` and class docstrings, with line numbers and file failure warnings.
