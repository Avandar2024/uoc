#!/usr/bin/env python3
"""Read-only audit of a converted Parquet tree against its original NPZ files."""
import argparse
import json
from pathlib import Path

from npz_parquet import digest_file, read_members, read_parquet_members


def verify(source: Path, output: Path) -> int:
    if not source.is_dir():
        raise ValueError(f"missing source directory: {source}")
    manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
    if manifest['version'] != 1:
        raise ValueError("unsupported manifest version")
    records = manifest['archives']
    by_name = {r['source']: r for r in records}
    sources = {p.relative_to(source).as_posix() for p in source.rglob('*.npz') if p.is_file() and not p.is_symlink()}
    if len(by_name) != len(records) or by_name.keys() != sources:
        raise ValueError("duplicate, missing or unexpected manifest source")
    outputs = {p.relative_to(output).as_posix() for p in output.rglob('*.parquet') if p.is_file() and not p.is_symlink()}
    if outputs != {f'{name}.parquet' for name in sources}:
        raise ValueError("missing or unexpected Parquet file")
    for i, name in enumerate(sorted(sources), 1):
        original, converted = source / name, output / f'{name}.parquet'
        record = by_name[name]
        if (record['output'] != f'{name}.parquet' or record['source_sha256'] != digest_file(original)
                or record['source_bytes'] != original.stat().st_size or record['output_bytes'] != converted.stat().st_size):
            raise ValueError(f"manifest mismatch: {name}")
        members = read_members(original)
        if record['members'] != len(members) or members != read_parquet_members(converted):
            raise ValueError(f"archive member mismatch: {name}")
        if i % 1000 == 0:
            print(f'[verify] {i}/{len(sources)}', flush=True)
    return len(sources)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    print(f'[done] verified {verify(args.source, args.output)} archives')
