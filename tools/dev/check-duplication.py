#!/usr/bin/env python3
"""Reproducible 6-line duplicate-block measurement for UDE Rust sources.

A block is six consecutive non-empty, non-comment, stripped lines. It is
counted as duplicate when the same block appears at least twice. Raw window
counts overlap; `unique_blocks` and `redundant` are the useful numbers.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path

PROD = {"ude-core", "ude-gpu", "ude-service", "ude-mcp", "ude-cli", "ude-project", "ude-encode", "ude-matte"}


def files(root: Path, scope: str):
    for path in root.glob("crates/*/src/**/*.rs"):
        crate = path.parts[-4] if len(path.parts) >= 4 else path.parent.name
        # path is .../crates/<crate>/src/...
        crate = path.relative_to(root).parts[1]
        if scope == "prod" and crate not in PROD:
            continue
        if scope == "experiment" and crate in PROD:
            continue
        lines = []
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            line = line.strip()
            if line and not line.startswith("//"):
                lines.append(line)
        yield crate, path, lines


def measure(root: Path, scope: str, window: int):
    seen = Counter()
    places = defaultdict(list)
    for crate, path, lines in files(root, scope):
        for i in range(max(0, len(lines) - window + 1)):
            block = "\n".join(lines[i : i + window])
            digest = hashlib.sha1(block.encode()).hexdigest()
            seen[digest] += 1
            places[digest].append((crate, str(path.relative_to(root)), i + 1))
    dup = {k: n for k, n in seen.items() if n > 1}
    return {
        "scope": scope,
        "window": window,
        "duplicate_windows": sum(dup.values()),
        "unique_blocks": len(dup),
        "redundant_occurrences": sum(n - 1 for n in dup.values()),
        "top": [
            {
                "count": n,
                "crates": dict(Counter(p[0] for p in places[k]).most_common()),
                "first": {"path": places[k][0][1], "line": places[k][0][2]},
            }
            for k, n in sorted(dup.items(), key=lambda kv: -kv[1])[:10]
        ],
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2] / "engine")
    parser.add_argument("--scope", choices=["all", "prod", "experiment"], default="prod")
    parser.add_argument("--window", type=int, default=6)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    report = measure(args.root.resolve(), args.scope, args.window)
    if args.json:
        print(json.dumps(report, indent=2, ensure_ascii=False))
        return
    print(f"scope={report['scope']} window={report['window']}")
    print(f"duplicate_windows={report['duplicate_windows']} unique_blocks={report['unique_blocks']} redundant={report['redundant_occurrences']}")
    for row in report["top"]:
        print(f"  {row['count']}x {row['first']['path']}:{row['first']['line']} {row['crates']}")


if __name__ == "__main__":
    main()
