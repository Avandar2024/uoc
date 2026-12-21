# AI lifecycle task

Read `docs/AI_BEHAVIOR_SOURCE_MAP.md` before changing planning; follow `AGENTS.md` and the applicable milestone. Decompiled source is evidence only and must not be executed. Preserve exactly 23 registered mission config keys; do not silently add other classes. Preserve configured order, one outstanding action, trusted post-action feedback, and observation-only `BoardQuery`/`FutureOverlay`. Missing evaluators or unported algorithms fail explicitly; do not turn budget exhaustion into a completed plan. Cite source paths/lines for new behavioral claims and mark confidence.

Acceptance: AI contract checker, focused planning/runtime tests, and observation-boundary checks pass. Use `./scripts/dev python3 -u scripts/test_progress.py --mode ai --heartbeat 5` where applicable; report actual commands.
