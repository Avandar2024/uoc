## v1.3 — M2 action-record lifecycle and phase transitions

See `CHANGELOG_LIFECYCLE.md`. Committed ordinal/history, `EndTurn`/`DeploymentEnd`, full
patch coverage and atomic rejection fixtures; no movement/combat/supply rule.

## v1.2 — validated scenario bootstrap and faction observation

See `CHANGELOG_SCENARIO.md`. Hex-map construction, scenario validation, authoritative
bootstrap and source-verified faction visibility; no gameplay formula.

## v0.6 — 63 source actions as Rust framework

See `CHANGELOG_ACTIONS.md` and `docs/ACTION_CONTRACTS.md`.

# Changelog

## 0.2.0 — source-informed structural rebuild

Based on `decompiled.tar` (272 `uoc2` Python files; 90 contain 181 PyLingual failure markers; 63 action methods inventoried from Game).

- Split original flat state into scenario definition, per-battle authority, campaign persistence and faction observation.
- Expanded game action inventory to movement route, deployment, HQ, bridges, theater assets, cards, trucks, combat, special actions.
- Modeled unit active/suppressed steps, experience, AP/MP, entrenchment, supply, specialists, HQ relationships.
- Added HQ force pools, objectives, stragglers, sources/hubs, bridge/weather/ownership/fog/intel/card/theater data.
- Defined reversible patches for every represented runtime state field and a clone-before-commit transactional baseline, with 3 proof-of-contract tests.
- AI uses MissionPipeline/FutureOverlay and receives viewer-safe observation rather than complete hidden state.
- Bevy update stages are separated and keep both success and error command results.
- Added 10 milestone plans, full action index, source audit, source reliability and unresolved-rule ledger.
- No specific rules or importer are claimed to be implemented; Bevy 0.20.1 is pinned; Rust compilation not verified in this environment.
