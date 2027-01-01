#!/usr/bin/env python3
"""Observable local test runner: stage counter, live output, heartbeat, bounded steps.

Examples:
  python3 -u scripts/test_progress.py --mode quick
  python3 -u scripts/test_progress.py --mode full --heartbeat 5
  python3 -u scripts/test_progress.py --mode full --show-test-output
  python3 -u scripts/test_progress.py --mode map --heartbeat 5
  python3 -u scripts/test_progress.py --mode static

Prefers cargo-nextest when available. By default Cargo output is concise;
stage status, heartbeats, failures and timeout reporting remain visible.
The first Bevy build can take considerable time; not a proof of a hang.
"""
from __future__ import annotations
import argparse
import os
from pathlib import Path
import queue
import shutil
import signal
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
STATIC = [
    [sys.executable, "scripts/check_architecture.py"],
    [sys.executable, "scripts/check_error_contracts.py"],
    [sys.executable, "scripts/check_bridge_contracts.py"],
    [sys.executable, "scripts/check_source_audit.py"],
    [sys.executable, "scripts/check_action_inventory.py"],
    [sys.executable, "scripts/test_action_inventory.py", "-v"],
    [sys.executable, "scripts/check_rendering_contracts.py"],
    [sys.executable, "scripts/check_persistence_contracts.py"],
    [sys.executable, "scripts/check_ai_contracts.py"],
    [sys.executable, "scripts/check_strategy_contracts.py"],
]


def test_command(mode: str, show_test_output: bool = False) -> list[str]:
    if mode == "campaign-replay":
        return ["cargo", "test", "--locked", "-p", "uoc-sim-cli", "--test", "campaign_replay", "--", "--ignored", "--nocapture"]
    if mode == "campaign":
        return ["cargo", "test", "--locked", "-p", "uoc-campaign", "-p", "uoc-sim-cli", *(["--", "--nocapture"] if show_test_output else [])]
    if mode == "projection":
        return ["cargo", "test", "-p", "uoc-simulation", "-p", "uoc-presentation",
                "--lib", "projection_benchmark", "--", "--ignored", "--nocapture", "--test-threads=1"]
    if mode == "simulation":
        return ["cargo", "test", "-p", "uoc-simulation", *(["--", "--nocapture"] if show_test_output else [])]
    if mode == "logistics":
        return ["cargo", "test", *([] if show_test_output else ["--quiet"]), "-p", "uoc-logistics", *(["--", "--nocapture"] if show_test_output else [])]
    if mode == "strategy":
        # Pure-Rust only: avoids compiling Bevy/PBR/runtime during iterative AI work.
        return ["cargo", "test", *([] if show_test_output else ["--quiet"]), "-p", "uoc-planning", "--lib", *(["--", "--nocapture"] if show_test_output else [])]
    full = mode == "full"
    if full:
        packages = []
    elif mode == "persistence":
        packages = ["-p", "uoc-persistence"]
    elif mode == "ai":
        packages = ["-p", "uoc-planning", "-p", "uoc-runtime", "--features", "uoc-runtime/ai-support"]
    else:
        packages = ["-p", "uoc-rendering", "-p", "uoc-presentation", "-p", "uoc-runtime", "-p", "uoc-game", "-p", "uoc-planning"]
    if shutil.which("cargo-nextest"):
        return ["cargo", "nextest", "run", *( ["--workspace"] if full else []), *packages,
                "--show-progress=counter", "--status-level=" + ("all" if show_test_output else "fail"),
                *(["--success-output=immediate"] if show_test_output else []), "--no-fail-fast"]
    return ["cargo", "test", *([] if show_test_output else ["--quiet"]), *( ["--workspace"] if full else []), *packages, *(["--", "--nocapture"] if show_test_output else [])]


def run_step(command: list[str], index: int, total: int, heartbeat: int, limit: int) -> int:
    started = time.monotonic()
    print(f"\n[{index}/{total}] START {' '.join(command)}", flush=True)
    process = subprocess.Popen(
        command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, bufsize=1, start_new_session=(os.name == "posix"),
    )
    lines: queue.Queue[str | None] = queue.Queue()

    def reader() -> None:
        assert process.stdout is not None
        for line in process.stdout:
            lines.put(line)
        lines.put(None)

    threading.Thread(target=reader, daemon=True).start()
    finished_output = False
    next_heartbeat = started + heartbeat
    try:
        while not (finished_output and process.poll() is not None):
            try:
                item = lines.get(timeout=0.2)
                if item is None:
                    finished_output = True
                else:
                    print(item, end="", flush=True)
            except queue.Empty:
                pass
            now = time.monotonic()
            if now >= next_heartbeat:
                print(f"[heartbeat {index}/{total}] running {now - started:.0f}s: {' '.join(command)}", flush=True)
                next_heartbeat = now + heartbeat
            if limit > 0 and now - started >= limit:
                print(f"[TIMEOUT {index}/{total}] exceeded {limit}s; terminating process tree", flush=True)
                terminate(process)
                process.wait()
                return 124
        result = process.wait()
    except KeyboardInterrupt:
        print("\n[INTERRUPTED] cancelling current step", flush=True)
        terminate(process)
        process.wait()
        raise
    elapsed = time.monotonic() - started
    print(f"[{index}/{total}] {'PASS' if result == 0 else 'FAIL'} {elapsed:.1f}s exit={result}", flush=True)
    return result


def terminate(process: subprocess.Popen[str]) -> None:
    if process.poll() is not None:
        return
    if os.name == "posix":
        os.killpg(process.pid, signal.SIGTERM)
    else:
        process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        if os.name == "posix":
            os.killpg(process.pid, signal.SIGKILL)
        else:
            process.kill()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("campaign-replay", "campaign", "projection", "simulation", "static", "quick", "persistence", "ai", "strategy", "logistics", "dataflow", "map", "vector", "control", "features", "parquet", "verus", "full"), default="quick")
    parser.add_argument("--heartbeat", type=int, default=10, help="seconds between activity messages")
    parser.add_argument("--show-test-output", action="store_true", help="show successful test output and detailed test status")
    parser.add_argument("--timeout", type=int, default=1200, help="seconds per command; zero disables")
    args = parser.parse_args()
    if args.heartbeat < 1 or args.timeout < 0:
        parser.error("heartbeat must be >=1 and timeout must be >=0")
    steps = list(STATIC)
    if args.mode == "verus":
        # `cargo-verus` is the official Cargo integration; accepting a plain
        # `verus` binary here would bypass verification of the complete locked kernel crate.
        if shutil.which("cargo") is None or shutil.which("cargo-verus") is None:
            print(
                "[ERROR] Verus mode requires Cargo and the official cargo-verus "
                "subcommand (see docs/VERUS.md).",
                file=sys.stderr,
            )
            return 127
        steps.append([
            "cargo", "verus", "verify", "--locked",
            "-p", "uoc-kernel", "--features", "verus",
            "--target-dir", "target/verus",
            "--fwd-verus-args-to", "roots",
            "--", "--no-external-by-default", "--no-cheating",
        ])
    elif args.mode == "parquet":
        steps.append([sys.executable, "scripts/test_npz_parquet.py"])
    elif args.mode != "static":
        if shutil.which("cargo") is None:
            print("[ERROR] cargo not found; run --mode static or install Rust toolchain", file=sys.stderr)
            return 127
        if args.mode == "dataflow":
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-numerics", "--features", "incremental-dataflow", "--test", "incremental_dataflow", *(["--", "--nocapture"] if args.show_test_output else [])])
        elif args.mode == "map":
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-simulation", "installed_map_runs_terrain_only_search", "--", "--ignored", *(["--nocapture"] if args.show_test_output else [])])
        elif args.mode == "campaign-replay":
            steps.append(["cargo", "test", "--locked", "-p", "uoc-campaign", "installed_", "--", "--ignored", "--nocapture"])
            steps.append(test_command(args.mode, args.show_test_output))
        elif args.mode == "vector":
            steps.append(["cargo", "test", "--locked", "-p", "uoc-spatial", "--lib"])
            steps.append(["cargo", "test", "--locked", *([] if args.show_test_output else ["--quiet"]),
                          "-p", "uoc-numerics", "--lib", "--", "legacy_hex_geometry::tests", "vector_raster::tests"])
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-numerics", "installed_vector_archives_smoke", "--", "--ignored", *(["--nocapture"] if args.show_test_output else [])])
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-spatial", "installed_vector_edges_are_symmetric", "--", "--ignored", *(["--nocapture"] if args.show_test_output else [])])
        elif args.mode == "control":
            steps.append(["cargo", "test", "--locked", "-p", "uoc-scenario", "installed_ardennes_preserves_boundary_edges", "--", "--ignored"])
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-numerics", "control_raster::tests"])
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-scenario", "installed_initial_control_loads_both_phase_owners", "--", "--ignored", *(["--nocapture"] if args.show_test_output else [])])
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-simulation", "installed_initial_control_drives_owned_search", "--", "--ignored", *(["--nocapture"] if args.show_test_output else [])])
            for package, test in [
                ("uoc-scenario", "installed_st_vith_declared_sources"),
                ("uoc-scenario", "installed_nordwind_imports_playable_objects"),
                ("uoc-scenario", "installed_st_vith_imports_pontoon_and_destroyed_bridges"),
                ("uoc-scenario", "installed_bridge_override_marks_matching_map_bridge_destroyed"),
                ("uoc-simulation", "installed_destroyed_bridge_drives_owned_search"),
                ("uoc-simulation", "installed_st_vith_pontoon_reaches_supply"),
                ("uoc-simulation", "installed_st_vith_trucks_use_live_routes"),
                ("uoc-simulation", "installed_st_vith_deployment_handoff_round_trip"),
                ("uoc-simulation", "installed_st_vith_combat_refreshes_both_networks"),
                ("uoc-simulation", "installed_hq_command_from_routed_bootstrap"),
                ("uoc-simulation", "installed_overlord_ship_supplies_owned_beach"),
            ]:
                steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", package, test, "--", "--ignored", *(["--nocapture"] if args.show_test_output else [])])
            steps.append([sys.executable, "scripts/test_city_overlay.py"])
        elif args.mode == "features":
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-scenario", "installed_map_feature_tiles_load", "--", "--ignored", *(["--nocapture"] if args.show_test_output else [])])
        else:
            steps.append(test_command(args.mode, args.show_test_output))
        if args.mode == "ai":
            steps.append(["cargo", "check", *([] if args.show_test_output else ["--quiet"]), "-p", "uoc-runtime", "--features", "ai-support"])
        if args.mode == "full":
            # These private adapters have no live system registration in default builds.
            steps.append([
                "cargo", "test", "--locked", "-p", "uoc-runtime", "--lib",
                "--features", "ai-support,save-support", "--", "ai_contract::", "save_bridge::",
                *(["--nocapture"] if args.show_test_output else []),
            ])
            # Nextest intentionally doesn't run doctests; always validate them separately.
            steps.append(["cargo", "test", *([] if args.show_test_output else ["--quiet"]), "--workspace", "--doc"])
    print(f"[PLAN] mode={args.mode}, stages={len(steps)}, heartbeat={args.heartbeat}s, timeout={args.timeout}s", flush=True)
    overall = time.monotonic()
    for i, command in enumerate(steps, 1):
        status = run_step(command, i, len(steps), args.heartbeat, args.timeout)
        if status != 0:
            print(f"[STOP] stage {i}/{len(steps)} failed; elapsed={time.monotonic() - overall:.1f}s", flush=True)
            return status
    print(f"[DONE] {len(steps)}/{len(steps)} stages passed in {time.monotonic() - overall:.1f}s", flush=True)
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
