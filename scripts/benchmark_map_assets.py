#!/usr/bin/env python3
"""Compare warm-cache Python map-array reads (Linux; run inside the flake)."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import resource
from statistics import median
import subprocess
import sys
from time import perf_counter


def sample(directory, fmt):
    import numpy as np
    if fmt == 'parquet':
        from npz_parquet import read_parquet_members

    paths = sorted(directory.glob('*.npz' if fmt == 'npz' else '*.npz.parquet'))
    if not paths:
        raise ValueError(f'no {fmt} files in {directory}')
    # Prime the filesystem cache, not the decoder; exclude imports and I/O warmup.
    for path in paths:
        with path.open('rb') as f:
            while f.read(65536):
                pass
    start = perf_counter()
    arrays = []
    for path in paths:
        if fmt == 'npz':
            with np.load(path, allow_pickle=False) as archive:
                arrays.extend((path.name, key + '.npy', archive[key]) for key in archive.files)
        else:
            arrays.extend((path.name.removesuffix('.parquet'), name, np.load(io.BytesIO(data), allow_pickle=False))
                          for name, data in read_parquet_members(path))
    seconds = perf_counter() - start
    rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024
    # Verify equal work outside the measured interval.
    digest = hashlib.sha256()
    for path, name, array in arrays:
        digest.update(json.dumps([path, name, array.dtype.str, array.shape]).encode())
        digest.update(array.tobytes())
    return dict(ms=seconds * 1000, rss_mib=rss, arrays=len(arrays), digest=digest.hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path, help='original map game_data directory')
    parser.add_argument('derived', type=Path, help='matching Parquet directory')
    parser.add_argument('--runs', type=int, default=7)
    parser.add_argument('--worker', choices=['npz', 'parquet'], help=argparse.SUPPRESS)
    args = parser.parse_args()
    dirs = {'npz': args.source, 'parquet': args.derived}
    if args.worker:
        print(json.dumps(sample(dirs[args.worker], args.worker)))
        return
    if args.runs < 1:
        parser.error('runs must be positive')
    results = {fmt: [] for fmt in dirs}
    reference = None
    for i in range(args.runs):
        for fmt in (list(dirs) if i % 2 == 0 else reversed(dirs)):
            cmd = [sys.executable, __file__, args.source, args.derived, '--worker', fmt]
            row = json.loads(subprocess.check_output(cmd, env={**os.environ, 'POLARS_MAX_THREADS': '2'}))
            if reference is not None and row['digest'] != reference:
                raise ValueError('decoded arrays differ; timing comparison invalid')
            reference = row['digest']
            results[fmt].append(row)
    for fmt, rows in results.items():
        print(f"{fmt}: {rows[0]['arrays']} arrays; median of {len(rows)}: "
              f"{median(r['ms'] for r in rows):.2f} ms, peak RSS {median(r['rss_mib'] for r in rows):.1f} MiB")


if __name__ == '__main__':
    main()
