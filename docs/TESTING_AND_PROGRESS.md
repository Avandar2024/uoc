# Testing and progress

Run commands through `./scripts/dev` on this workspace. Use the observable test runner, **not** raw `cargo test --workspace` as the normal local development command.

```sh
./scripts/dev python3 -u scripts/test_progress.py --mode static               # dependency/API checks only
./scripts/dev python3 -u scripts/test_progress.py --mode quick --heartbeat 5 # focused rendering + bridge tests
./scripts/dev python3 -u scripts/test_progress.py --mode full --heartbeat 10 # workspace, runtime adapters, doctests
```

- Full mode keeps the default workspace build and separately tests the private runtime adapters with `ai-support` and `save-support` together. AI mode runs the AI adapter tests and checks its non-test build. Neither adapter registers a live Bevy system.
- Every step prints `[i/N] START/PASS/FAIL` and elapsed seconds. The parent prints `[heartbeat]` every 10 seconds (configurable), including when Cargo is silently compiling shaders or tests.
- Steps are bounded with `--timeout 1200` (default, 20 min per command). On Unix a hung command and its subprocess group receive SIGTERM, followed by SIGKILL. Use `--timeout 2400` for slow cold builds, or `--timeout 0` to disable.
- If installed, [cargo-nextest](https://nexte.st/) prints per-test status/progress and terminates tests after the configured slow periods. Otherwise the runner uses `cargo test -- --nocapture`, and the wrapper timeout still applies at the command level.
- `.config/nextest.toml` marks a test slow after 20 sec, terminates at 120 sec, and gives specifically named integration/end-to-end tests a larger budget. This is a policy, not proof that a test is looping.
- Do not run all workspace tests on every implementation step. First run `--mode static`, then `--mode quick`, then `--mode full` at milestones/CI.
- `cargo test` may have long **first compilation** of Bevy; test progress counters do not measure compilation. The wrapper heartbeat specifically covers that interval.

If a test is unexpectedly slow, use `cargo nextest run --show-progress=bar -E 'test(the_name)'` (when nextest is installed) to isolate it. Never replace an expensive integration test with a fake passing stub just to make the suite faster.
