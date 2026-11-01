#!/usr/bin/env python3
"""Observable local test runner: stage counter, live output, heartbeat, bounded steps.

Examples:
  python3 -u scripts/test_progress.py --mode quick
  python3 -u scripts/test_progress.py --mode full --heartbeat 5
  python3 -u scripts/test_progress.py --mode static

Prefers cargo-nextest for per-test status and slow-test termination. With plain
cargo test, this wrapper still reports activity and enforces a process timeout.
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
    [sys.executable, "scripts/check_action_inventory.py"],
    [sys.executable, "scripts/check_rendering_contracts.py"],
    [sys.executable, "scripts/check_persistence_contracts.py"],
    [sys.executable, "scripts/check_ai_contracts.py"],
    [sys.executable, "scripts/check_strategy_contracts.py"],
]


def test_command(mode: str) -> list[str]:
    if mode == "strategy":
        # Pure-Rust only: avoids compiling Bevy/PBR/runtime during iterative AI work.
        return ["cargo", "test", "-p", "uoc-planning", "--lib", "--", "--nocapture"]
    full = mode == "full"
    packages = [] if full else (["-p", "uoc-persistence"] if mode == "persistence" else (["-p", "uoc-planning", "-p", "uoc-runtime"] if mode == "ai" else ["-p", "uoc-rendering", "-p", "uoc-presentation", "-p", "uoc-runtime", "-p", "uoc-game", "-p", "uoc-planning"]))
    if shutil.which("cargo-nextest"):
        return ["cargo", "nextest", "run", *( ["--workspace"] if full else []), *packages,
                "--show-progress=counter", "--status-level=all", "--no-fail-fast"]
    return ["cargo", "test", *( ["--workspace"] if full else []), *packages, "--", "--nocapture"]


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
    parser.add_argument("--mode", choices=("static", "quick", "persistence", "ai", "strategy", "full"), default="quick")
    parser.add_argument("--heartbeat", type=int, default=10, help="seconds between activity messages")
    parser.add_argument("--timeout", type=int, default=1200, help="seconds per command; zero disables")
    args = parser.parse_args()
    if args.heartbeat < 1 or args.timeout < 0:
        parser.error("heartbeat must be >=1 and timeout must be >=0")
    steps = list(STATIC)
    if args.mode != "static":
        if shutil.which("cargo") is None:
            print("[ERROR] cargo not found; run --mode static or install Rust toolchain", file=sys.stderr)
            return 127
        steps.append(test_command(args.mode))
        if args.mode == "ai":
            steps.append(["cargo", "check", "-p", "uoc-runtime", "--features", "ai-support"])
        if args.mode == "full":
            # Nextest intentionally doesn't run doctests; always validate them separately.
            steps.append(["cargo", "test", "--workspace", "--doc"])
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
