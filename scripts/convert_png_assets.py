#!/usr/bin/env python3
"""Produce lossless WebP derivatives without modifying original game assets.

Pixel streams are decoded to RGBA16 and hashed before accepting an output.
Identical source files share hard-linked derivatives. A JSON manifest maps
every input path to its derivative and preserves its source content hash.
Image metadata remains authoritative in the original file, not the derivative.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def file_hash(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def pixel_hash(path: Path) -> str:
    proc = subprocess.Popen(
        ["magick", str(path), "-alpha", "on", "-depth", "16", "rgba:-"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env={**os.environ, "MAGICK_THREAD_LIMIT": "1"},
    )
    assert proc.stdout is not None and proc.stderr is not None
    digest = hashlib.file_digest(proc.stdout, "sha256").hexdigest()
    stderr = proc.stderr.read()
    if proc.wait() != 0:
        raise RuntimeError(f"image decode failed for {path}: {stderr.decode(errors='replace')}")
    return digest


def convert_one(source: Path, work: Path, digest: str) -> dict:
    candidate = work / f"{digest}.webp"
    proc = subprocess.run(
        ["magick", str(source), "-define", "webp:lossless=true", "-define", "webp:exact=true", str(candidate)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        env={**os.environ, "MAGICK_THREAD_LIMIT": "1"},
    )
    if proc.returncode:
        candidate.unlink(missing_ok=True)
        return {"format": "png", "reason": "encode failed"}
    if candidate.stat().st_size >= source.stat().st_size:
        candidate.unlink()
        return {"format": "png", "reason": "not smaller"}
    try:
        source_pixels = pixel_hash(source)
        output_pixels = pixel_hash(candidate)
    except RuntimeError:
        candidate.unlink(missing_ok=True)
        return {"format": "png", "reason": "decode failed"}
    if source_pixels != output_pixels:
        candidate.unlink()
        return {"format": "png", "reason": "pixel mismatch"}
    return {"format": "webp", "rgba16_sha256": source_pixels}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--workers", type=int, default=8)
    args = parser.parse_args()
    source = args.source.resolve(strict=True)
    output = args.output.resolve()
    if args.workers < 1 or source == output or source in output.parents or output in source.parents:
        parser.error("choose distinct non-overlapping source and output directories and positive workers")
    if output.exists():
        parser.error("output already exists; choose a new directory")
    if not shutil.which("magick"):
        parser.error("ImageMagick magick executable is required")
    started = time.monotonic()
    paths = sorted(p for p in source.rglob("*") if p.is_file() and p.suffix.lower() == ".png")
    groups: dict[str, list[Path]] = {}
    for index, path in enumerate(paths, 1):
        groups.setdefault(file_hash(path), []).append(path)
        if index % 2000 == 0:
            print(f"[hash] {index}/{len(paths)}", flush=True)
    output.mkdir(parents=True)
    records = []
    with tempfile.TemporaryDirectory(prefix="uoc-webp-", dir=output) as work_dir:
        work = Path(work_dir)
        with ThreadPoolExecutor(max_workers=args.workers) as pool:
            pending = {pool.submit(convert_one, group[0], work, digest): (digest, group) for digest, group in groups.items()}
            for index, future in enumerate(as_completed(pending), 1):
                digest, group = pending[future]
                result = future.result()
                cached = work / f"{digest}.webp"
                for path in group:
                    relative = path.relative_to(source)
                    target = output / (relative.with_suffix(".webp") if result["format"] == "webp" else relative)
                    target.parent.mkdir(parents=True, exist_ok=True)
                    if result["format"] == "webp":
                        os.link(cached, target)
                    else:
                        shutil.copyfile(path, target)
                    records.append({"source": relative.as_posix(), "output": target.relative_to(output).as_posix(), "source_sha256": digest, "source_bytes": path.stat().st_size, "output_bytes": target.stat().st_size, **result})
                if index % 100 == 0 or index == len(groups):
                    print(f"[convert] {index}/{len(groups)} unique files, {time.monotonic() - started:.0f}s", flush=True)
    records.sort(key=lambda item: item["source"])
    manifest = {"version": 1, "description": "Derived images; original PNG metadata remains in source assets", "images": records}
    (output / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    input_bytes = sum(item["source_bytes"] for item in records)
    output_bytes = sum(item["output_bytes"] for item in records)
    converted = sum(item["format"] == "webp" for item in records)
    print(f"[done] {converted}/{len(records)} converted; logical bytes {input_bytes} -> {output_bytes}; {time.monotonic() - started:.1f}s", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
