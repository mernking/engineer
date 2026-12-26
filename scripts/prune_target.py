#!/usr/bin/env python3
"""Prune duplicate-hash build artifacts from target/debug/deps.

Keeps the two newest artifact hashes per crate (build + test profiles)
and deletes the rest. Cargo rebuilds anything it still needs, so this
is safe — it only costs rebuild time. Run when the disk fills up:
    python3 scripts/prune_target.py [target/debug/deps]
"""
import os, re, sys
from collections import defaultdict

deps = sys.argv[1] if len(sys.argv) > 1 else "target/debug/deps"
pat = re.compile(r"^lib(.+)-([0-9a-f]{16})\.(rlib|rmeta|so|dylib|a)$")
groups = defaultdict(list)
files = []

for name in os.listdir(deps):
    m = pat.match(name)
    if not m:
        continue
    path = os.path.join(deps, name)
    try:
        mt = os.path.getmtime(path)
    except OSError:
        continue
    groups[m.group(1)].append((mt, m.group(2)))
    files.append((name, m.group(1), m.group(2)))

keep = {}
for crate, items in groups.items():
    by_hash = {}
    for mt, h in items:
        by_hash[h] = max(mt, by_hash.get(h, 0))
    newest = sorted(by_hash.items(), key=lambda kv: -kv[1])[:2]
    keep[crate] = {h for h, _ in newest}

removed = 0
freed = 0
for name, crate, h in files:
    if h not in keep[crate]:
        path = os.path.join(deps, name)
        try:
            freed += os.path.getsize(path)
            os.remove(path)
            removed += 1
        except OSError as e:
            print(f"skip {name}: {e}", file=sys.stderr)
print(f"removed {removed} files, freed {freed / 1e9:.2f} GB")
