#!/usr/bin/env python3
"""Check the pinned source inventory. Optional archive files are read as bytes only."""
import argparse
import csv
import hashlib
from pathlib import Path, PurePosixPath
import re

AUDIT = Path(__file__).resolve().parents[1] / "docs/source_audit.csv"
COLUMNS = ["source_path", "lines", "failure_markers", "sha256"]


def check(archive: Path | None) -> None:
    names = set()
    marked = markers = 0
    with AUDIT.open(encoding="utf-8", newline="") as stream:
        rows = csv.DictReader(stream)
        if rows.fieldnames != COLUMNS:
            raise ValueError("unexpected source audit columns")
        for row in rows:
            if None in row or None in row.values():
                raise ValueError(f"malformed row {rows.line_num}")
            name = row["source_path"]
            path = PurePosixPath(name)
            if (path.is_absolute() or ".." in path.parts or str(path) != name
                    or path.suffix != ".py" or name in names):
                raise ValueError(f"invalid or duplicate source path: {name}")
            names.add(name)
            lines, count = int(row["lines"]), int(row["failure_markers"])
            if lines < 0 or count < 0 or not re.fullmatch("[0-9a-f]{64}", row["sha256"]):
                raise ValueError(f"invalid audit metadata: {name}")
            marked += count > 0
            markers += count
            if archive is not None:
                source = (archive / path).resolve(strict=True)
                if not source.is_relative_to(archive):
                    raise ValueError(f"source escapes archive: {name}")
                data = source.read_bytes()
                actual = (len(data.splitlines()), data.count(b"Failure:"), hashlib.sha256(data).hexdigest())
                if actual != (lines, count, row["sha256"]):
                    raise ValueError(f"line count, failure markers or SHA-256 mismatch: {name}")
    if (len(names), marked, markers) != (272, 90, 181):
        raise ValueError(f"unexpected totals: {len(names)} files, {marked} marked, {markers} markers")
    if archive is not None:
        extra = sorted(p.relative_to(archive).as_posix() for p in archive.rglob("*.py")
                       if p.is_file() and p.relative_to(archive).as_posix() not in names)
        if extra:
            raise ValueError(f"unlisted source files: {extra}")
    scope = "manifest only" if archive is None else "manifest and local bytes"
    print(f"Source audit ({scope}): {len(names)} files, {marked} marked, {markers} markers")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="extracted uoc2 directory")
    args = parser.parse_args()
    try:
        check(args.source.resolve(strict=True) if args.source is not None else None)
    except (OSError, ValueError, csv.Error) as error:
        parser.error(str(error))
