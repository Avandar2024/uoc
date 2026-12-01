#!/usr/bin/env python3
"""Convert selected NPZ archives to Parquet with Polars, without unpickling.

Each Parquet row contains one original ZIP member, in original order. Its raw
NPY bytes preserve names, dtype, shape, Fortran order, object payloads and NPY
headers exactly. This layout supports heterogeneous arrays and opaque object
arrays without executing untrusted Python pickle data. It does not preserve the
original ZIP byte stream or ZIP compression metadata.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import time
import zipfile

os.environ.setdefault("POLARS_MAX_THREADS", "2")
import numpy as np
import polars as pl


def digest_file(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_members(path: Path) -> list[tuple[str, bytes]]:
    with zipfile.ZipFile(path) as archive:
        return [(entry.filename, archive.read(entry)) for entry in archive.infolist() if not entry.is_dir()]


def read_parquet_members(path: Path) -> list[tuple[str, bytes]]:
    frame = pl.read_parquet(path, columns=["member", "payload"])
    if frame.schema != {"member": pl.String, "payload": pl.Binary}:
        raise ValueError("unexpected Parquet asset schema")
    if frame.null_count().row(0) != (0, 0):
        raise ValueError("null archive member")
    return list(frame.iter_rows())


def numeric_series(path: Path, member: str) -> tuple[pl.Series, tuple[int, ...]]:
    """Return a flattened Polars Series and shape, rejecting object arrays.

    No pickle data is loaded. Callers must explicitly reshape using the returned
    shape; compound or unsupported NumPy dtypes remain explicit errors.
    """
    matches = [payload for name, payload in read_parquet_members(path) if name == member]
    if len(matches) != 1:
        raise ValueError("archive member is missing or duplicated")
    array = np.load(io.BytesIO(matches[0]), allow_pickle=False)
    if not isinstance(array, np.ndarray) or array.dtype.hasobject or array.dtype.fields is not None:
        raise ValueError("array type is not supported for numeric analysis")
    return pl.Series(member, array.ravel(order="C")), array.shape


def convert_one(source: Path, target: Path, level: int) -> dict:
    members = read_members(source)
    data = pl.DataFrame(
        {"member": [name for name, _ in members], "payload": [data for _, data in members]},
        schema={"member": pl.String, "payload": pl.Binary},
    )
    data.write_parquet(target, compression="zstd", compression_level=level, statistics=False)
    if read_parquet_members(target) != members:
        raise ValueError(f"Parquet member round-trip failed: {source}")
    return {"members": len(members), "source_bytes": source.stat().st_size, "output_bytes": target.stat().st_size}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--workers", type=int, default=8)
    parser.add_argument("--level", type=int, default=15, choices=range(1, 23))
    args = parser.parse_args()
    source = args.source.resolve(strict=True)
    output = args.output.resolve()
    if args.workers < 1 or source == output or source in output.parents or output in source.parents:
        parser.error("choose distinct non-overlapping directories and positive workers")
    if not source.is_dir():
        parser.error("source must be a directory")
    if output.exists():
        parser.error("output already exists")
    started = time.monotonic()
    paths = sorted(p for p in source.rglob("*.npz") if p.is_file() and not p.is_symlink())
    groups: dict[str, list[Path]] = {}
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        for i, (path, digest) in enumerate(zip(paths, pool.map(digest_file, paths)), 1):
            groups.setdefault(digest, []).append(path)
            if i % 5000 == 0:
                print(f"[hash] {i}/{len(paths)}", flush=True)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".uoc-parquet-build-", dir=output.parent) as staging:
        tree = Path(staging) / "tree"
        tree.mkdir()
        records = build_tree(source, tree, groups, args.level, args.workers, started)
        tree.rename(output)
    before = sum(x["source_bytes"] for x in records)
    after = sum(x["output_bytes"] for x in records)
    print(f"[done] {len(records)} archives, logical bytes {before} -> {after}, {time.monotonic() - started:.1f}s", flush=True)
    return 0


def build_tree(source: Path, output: Path, groups: dict[str, list[Path]], level: int, workers: int, started: float) -> list[dict]:
    records = []
    with tempfile.TemporaryDirectory(prefix="uoc-parquet-", dir=output) as work_dir:
        work = Path(work_dir)
        with ThreadPoolExecutor(max_workers=workers) as pool:
            pending = {pool.submit(convert_one, group[0], work / f"{digest}.parquet", level): (digest, group) for digest, group in groups.items()}
            for i, future in enumerate(as_completed(pending), 1):
                digest, group = pending[future]
                info = future.result()
                for path in group:
                    relative = path.relative_to(source)
                    target = output / relative.with_suffix(".npz.parquet")
                    target.parent.mkdir(parents=True, exist_ok=True)
                    os.link(work / f"{digest}.parquet", target)
                    records.append({"source": relative.as_posix(), "output": target.relative_to(output).as_posix(), "source_sha256": digest, **info})
                if i % 250 == 0 or i == len(groups):
                    print(f"[convert] {i}/{len(groups)} unique archives, {time.monotonic() - started:.0f}s", flush=True)
    records.sort(key=lambda item: item["source"])
    (output / "manifest.json").write_text(json.dumps({"version": 1, "compression": "zstd", "level": level, "archives": records}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return records


if __name__ == "__main__":
    raise SystemExit(main())
