#!/usr/bin/env python3
"""Compare two criterion baselines and print a Markdown table.

Used by .github/workflows/bench-pr.yml: the base branch is saved as baseline
`base`, the PR as `pr`, both in the same target/criterion directory.

    python3 tools/bench/compare.py --criterion-dir target/criterion

Standard library only.
"""

import argparse
import json
import os
import sys

# A change smaller than this is treated as noise.
NOISE = 0.05
# Slower than this gets a warning marker.
WARN = 0.10


def load(criterion_dir, baseline):
    """Map benchmark id -> mean time in ns, for one baseline."""
    out = {}
    for dirpath, _dirs, files in os.walk(criterion_dir):
        if os.path.basename(dirpath) != baseline:
            continue
        if "estimates.json" not in files or "benchmark.json" not in files:
            continue
        with open(os.path.join(dirpath, "benchmark.json")) as f:
            bench_id = json.load(f)["full_id"]
        with open(os.path.join(dirpath, "estimates.json")) as f:
            out[bench_id] = json.load(f)["mean"]["point_estimate"]
    return out


def fmt_time(ns):
    for unit, size in (("s", 1e9), ("ms", 1e6), ("µs", 1e3)):
        if ns >= size:
            return f"{ns / size:.2f} {unit}"
    return f"{ns:.0f} ns"


def mark(change):
    if change is None:
        return "🆕"
    if change > WARN:
        return "⚠️"
    if change < -NOISE:
        return "✅"
    return ""


def render(base, pr, title):
    lines = [f"## {title}", ""]
    if not pr:
        lines += ["No benchmark results for the PR.", ""]
        return "\n".join(lines)
    if not base:
        lines += ["_The base branch has no results for these benchmarks; showing PR numbers only._", ""]

    lines += [
        "| Benchmark | Base | PR | Change | |",
        "|---|---:|---:|---:|---|",
    ]
    slower = 0
    for bench_id in sorted(pr):
        new = pr[bench_id]
        old = base.get(bench_id)
        if old:
            change = new / old - 1
            change_s = f"{change * 100:+.1f}%"
            slower += change > WARN
        else:
            change, change_s = None, "-"
        old_s = fmt_time(old) if old else "-"
        lines.append(f"| `{bench_id}` | {old_s} | {fmt_time(new)} | {change_s} | {mark(change)} |")

    lines.append("")
    if slower:
        lines.append(f"⚠️ {slower} benchmark(s) more than {WARN * 100:.0f}% slower than the base.")
    lines.append(
        f"_Mean times. Changes under {NOISE * 100:.0f}% are noise. Advisory only; this never fails the PR._"
    )
    lines.append("")
    return "\n".join(lines)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--criterion-dir", required=True)
    p.add_argument("--base", default="base", help="baseline name of the base branch")
    p.add_argument("--pr", default="pr", help="baseline name of the PR")
    p.add_argument("--title", default="Benchmarks")
    args = p.parse_args(argv)

    base = load(args.criterion_dir, args.base)
    pr = load(args.criterion_dir, args.pr)
    sys.stdout.write(render(base, pr, args.title))


if __name__ == "__main__":
    main()
