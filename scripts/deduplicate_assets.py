#!/usr/bin/env python3
"""Share exact duplicate asset extents with copy-on-write reflinks.

Each path remains present with its own inode, so future writes are independent.
File contents and metadata are preserved. Requires a reflink-capable filesystem.
"""
import argparse
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import fcntl
import hashlib
import os
from pathlib import Path
import shutil
import stat
import tempfile

FICLONE = 0x40049409


def identity(path):
    st = path.stat()
    with path.open("rb") as src:
        digest = hashlib.file_digest(src, "sha256").digest()
    return digest, st.st_size, st.st_ino, st.st_dev, st.st_mtime_ns


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--apply", action="store_true", help="replace duplicate files with independent reflinks")
    parser.add_argument("--workers", type=int, default=8)
    args = parser.parse_args()
    if args.workers < 1:
        parser.error("workers must be positive")
    root = args.root.resolve(strict=True)
    paths = sorted(p for p in root.rglob("*") if p.is_file() and not p.is_symlink())
    groups = defaultdict(list)
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        for index, (path, info) in enumerate(zip(paths, pool.map(identity, paths)), 1):
            groups[(info[0], info[1], info[3])].append((path, info))
            if index % 10000 == 0:
                print(f"[hash] {index}/{len(paths)}", flush=True)
    candidates = sum(len(group) - 1 for group in groups.values() if len(group) > 1)
    total = sum(group[0][1][1] * (len(group) - 1) for group in groups.values() if len(group) > 1)
    print(f"[plan] {candidates} duplicate paths, {total} logical duplicate bytes", flush=True)
    changed = 0
    if args.apply:
        for group in groups.values():
            source, source_info = group[0]
            for target, info in group[1:]:
                if info[2] == source_info[2]:
                    continue
                # Do not replace a path modified since the hash pass.
                current = target.stat()
                if (current.st_ino, current.st_dev, current.st_size, current.st_mtime_ns) != (info[2], info[3], info[1], info[4]):
                    raise RuntimeError(f"file changed during deduplication: {target}")
                source_now = source.stat()
                if (source_now.st_ino, source_now.st_dev, source_now.st_size, source_now.st_mtime_ns) != (source_info[2], source_info[3], source_info[1], source_info[4]):
                    raise RuntimeError(f"source changed during deduplication: {source}")
                fd, name = tempfile.mkstemp(prefix=".uoc-dedup-", dir=target.parent)
                temp = Path(name)
                try:
                    with os.fdopen(fd, "wb") as dst, source.open("rb") as src:
                        fcntl.ioctl(dst.fileno(), FICLONE, src.fileno())
                    shutil.copystat(target, temp)
                    if stat.S_IMODE(temp.stat().st_mode) != stat.S_IMODE(current.st_mode):
                        raise RuntimeError(f"file mode could not be preserved: {target}")
                    os.replace(temp, target)
                finally:
                    temp.unlink(missing_ok=True)
                changed += 1
                if changed % 2000 == 0:
                    print(f"[reflink] {changed}/{candidates}", flush=True)
    print(f"[done] {changed} paths reflinked", flush=True)


if __name__ == "__main__":
    main()
