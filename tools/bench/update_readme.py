#!/usr/bin/env python3
"""Regenerate README.md and charts/*.svg on the bench-data branch.

Reads the history github-action-benchmark keeps in dev/bench/data.js and
draws one chart per benchmark file (suite). Used by
.github/workflows/benchmarks.yml:

    python3 tools/bench/update_readme.py --root bench-data-clone

Needs matplotlib.
"""

import argparse
import json
import os
import re
from collections import defaultdict

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

# Latest run slower than this times the previous run is listed as a regression.
REGRESSION = 1.5
# How many recent runs each chart shows.
HISTORY = 30

BG = "#f6f8fa"
ACCENT = "#0969da"


def load_entries(root):
    with open(os.path.join(root, "dev", "bench", "data.js")) as f:
        raw = f.read().strip().rstrip(";")
    raw = re.sub(r"^window\.BENCHMARK_DATA\s*=\s*", "", raw)
    data = json.loads(raw)
    # One key per workflow "name" input; we only store one.
    return next(iter(data["entries"].values()), [])


def collect(entries):
    """suite -> benchmark -> list of points (oldest first)."""
    suites = defaultdict(lambda: defaultdict(list))
    for e in entries:
        sha = e["commit"]["id"][:7]
        for b in e["benches"]:
            suite, _, name = b["name"].partition("::")
            if not name:
                suite, name = "other", b["name"]
            suites[suite][name].append({"sha": sha, "value": b["value"], "unit": b["unit"]})
    return suites


def to_ms(value, unit):
    scale = {"ns/iter": 1e-6, "us/iter": 1e-3, "ms/iter": 1.0}
    return value * scale.get(unit, 1e-6)


def chart(suite, benches, out_dir):
    names = sorted(benches)
    fig, axes = plt.subplots(len(names), 1, figsize=(10, 2.2 * len(names) + 0.8), squeeze=False)
    fig.patch.set_facecolor(BG)
    for ax, name in zip((a[0] for a in axes), names):
        pts = benches[name][-HISTORY:]
        xs = list(range(len(pts)))
        ys = [to_ms(p["value"], p["unit"]) for p in pts]
        ax.set_facecolor("#ffffff")
        ax.plot(xs, ys, color=ACCENT, linewidth=2, marker="o", markersize=4)
        ax.fill_between(xs, ys, alpha=0.08, color=ACCENT)
        ax.set_title(name, fontsize=10, pad=4, loc="left")
        ax.set_xticks(xs)
        ax.set_xticklabels([p["sha"] for p in pts], rotation=40, ha="right", fontsize=7)
        ax.set_ylabel("ms", fontsize=8)
        ax.set_ylim(bottom=0)
        ax.grid(True, linestyle="--", alpha=0.4)
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        if ys:
            ax.annotate(f"{ys[-1]:.3g} ms", xy=(xs[-1], ys[-1]), xytext=(5, 0),
                        textcoords="offset points", fontsize=8, va="center")
    fig.suptitle(suite, fontsize=13, fontweight="bold")
    plt.tight_layout()
    path = os.path.join(out_dir, f"{suite}.svg")
    plt.savefig(path, format="svg", bbox_inches="tight", facecolor=BG)
    plt.close(fig)
    return f"charts/{suite}.svg"


def regressions(suites):
    found = []
    for suite, benches in suites.items():
        for name, pts in benches.items():
            if len(pts) < 2:
                continue
            prev, last = pts[-2]["value"], pts[-1]["value"]
            if prev > 0 and last / prev > REGRESSION:
                found.append((f"{suite}::{name}", prev, last, pts[-1]["unit"]))
    return sorted(found, key=lambda r: -(r[2] / r[1]))


def readme(entries, suites, charts):
    lines = ["# Benchmark results", ""]
    if entries:
        c = entries[-1]["commit"]
        lines.append(f"Latest commit: [`{c['id'][:7]}`]({c['url']}): {c['message'].splitlines()[0]}")
        repo, run_id = os.environ.get("GITHUB_REPOSITORY"), os.environ.get("GITHUB_RUN_ID")
        if repo and run_id:
            lines.append(f"Latest run: [Actions run #{run_id}](https://github.com/{repo}/actions/runs/{run_id})")
        lines.append("")
    lines += [
        f"> {len(entries)} run(s) recorded, nightly from `master`. Charts show the last {HISTORY}.",
        "> Runs land on whichever self-hosted runner is free, so expect some noise.",
        "",
    ]
    regs = regressions(suites)
    if regs:
        lines += [
            "## Regressions",
            "",
            f"> Slower than {REGRESSION:.0%} of the previous run:",
            "",
            "| Benchmark | Previous | Latest | Change |",
            "|---|---:|---:|---:|",
        ]
        for name, prev, last, unit in regs:
            lines.append(f"| `{name}` | {prev:,.0f} {unit} | {last:,.0f} {unit} | +{(last / prev - 1) * 100:.0f}% |")
        lines.append("")
    for suite, path in charts.items():
        lines += [f"## {suite}", "", f"![{suite}]({path})", ""]
    lines += ["---", "", "[Interactive charts](dev/bench/index.html)", ""]
    return "\n".join(lines)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--root", required=True, help="checkout of the bench-data branch")
    args = p.parse_args(argv)

    entries = load_entries(args.root)
    suites = collect(entries)
    out_dir = os.path.join(args.root, "charts")
    os.makedirs(out_dir, exist_ok=True)
    charts = {suite: chart(suite, suites[suite], out_dir) for suite in sorted(suites)}
    with open(os.path.join(args.root, "README.md"), "w") as f:
        f.write(readme(entries, suites, charts))


if __name__ == "__main__":
    main()
