# Documentation guide

This directory contains project documentation for both readers and contributors. The documents remain at their existing paths so links from code, issues, and task contracts stay stable.

For gameplay changes, start with [Simulation rules](SIMULATION_RULES.md) for design decisions, command execution and testing. The [domain model and migration plan](SIMULATION_RULES.md#domain-model-and-migration-plan) covers milestones R2 through R7.

## For people exploring the project

Start with the short orientation documents, then use the detailed contracts as needed:

1. [Project README](../README.md) — what this repository is and is not.
2. [Architecture overview](ARCHITECTURE.md) — crate roles and current limitations; normative dependency rules live in [type boundaries](TYPE_BOUNDARIES.md).
3. [Legacy feature matrix](LEGACY_FEATURE_MATRIX.md) — porting status and confidence at a glance.
4. [Source evidence](SOURCE_EVIDENCE.md) and [open rule questions](RULE_QUESTIONS.md) — what is supported by evidence and what remains uncertain.
5. [Testing and progress](TESTING_AND_PROGRESS.md) — practical build/test commands.
6. [Local game assets](LOCAL_GAME_ASSETS.md) — optional licensed data setup.

### Technical design references

These are deeper design documents, not an onboarding sequence:

- [Type boundaries](TYPE_BOUNDARIES.md) — normative crate dependency and capability restrictions.
- [General contracts](CONTRACTS.md) and [action contracts](ACTION_CONTRACTS.md) — API and transaction invariants; [63-action inventory](action_inventory.csv).
- [ECS/simulation bridge](ECS_SIMULATION_BRIDGE.md) and [Bevy runtime](BEVY_RUNTIME.md).
- [Error architecture](ERROR_ARCHITECTURE.md), [numerical architecture](NUMERICAL_ARCHITECTURE.md), [kernel scope](KERNEL_SCOPE.md), and [persistence architecture](PERSISTENCE_ARCHITECTURE.md).
- [Rendering architecture](RENDERING_ARCHITECTURE.md), [AI source map](AI_BEHAVIOR_SOURCE_MAP.md), and [AI strategy architecture](AI_STRATEGY_ARCHITECTURE.md).
- [Porting map](PORTING_MAP.md) and [incremental dataflow pilot](INCREMENTAL_DATAFLOW.md).
- [Verus verification](VERUS.md).

### Reference and audit material

- [Source audit](source_audit.csv) — file-level archive audit data.
- [Asset storage assessment](ASSET_STORAGE_ASSESSMENT.md) — measurements for one local installation, not a license grant.

## For coding agents and implementers

Read [`../AGENTS.md`](../AGENTS.md) first. It is the sole repository-wide instruction set; read only the design references relevant to the files being changed. Task-specific contracts live under `../agent/`.

For domain-specific contracts, follow the relevant links in `AGENTS.md`. Avoid reading unrelated subsystem references.

The decompiled archive is evidence, not executable source or ground truth. Do not infer game behavior from a damaged method; record uncertainty and evidence as required by `AGENTS.md`.

## Authority

`../AGENTS.md` sets repository-wide rules. Applicable typed contracts and task acceptance criteria constrain the touched area. Evidence/status documents record uncertainty; they do not authorize guessed behavior.
