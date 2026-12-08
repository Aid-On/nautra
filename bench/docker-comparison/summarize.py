# SPDX-License-Identifier: Apache-2.0
# Reads what baselines.sh recorded and prints the tables: every value is the
# median of the repetitions, with the lowest and highest in brackets.
import glob, json, os, statistics, sys
from collections import defaultdict

R = sys.argv[1]


def spread(values, fmt="{:,.0f}"):
    values = sorted(values)
    return f"{fmt.format(statistics.median(values))} ({fmt.format(values[0])}..{fmt.format(values[-1])})"


def lines(name):
    path = os.path.join(R, name)
    return [json.loads(l) for l in open(path)] if os.path.exists(path) else []


# Start and CPU: the median of each hyperfine run, then their median and range.
def hyperfine(pattern, scale, fmt):
    runs = defaultdict(list)
    for path in sorted(glob.glob(os.path.join(R, pattern))):
        for result in json.load(open(path))["results"]:
            runs[result["command"]].append(result["median"] * scale)
    for name, values in runs.items():
        print(f"| {name} | {spread(values, fmt)} | {len(values)} |")


print("## Start, print one line, exit (ms; median of each run of hyperfine)\n")
print("| Runner | ms | repetitions |\n| --- | --- | --- |")
hyperfine("start-*.json", 1000, "{:,.1f}")
print("\n## xorshift64, 300 million rounds (s)\n")
print("| Runner | s | repetitions |\n| --- | --- | --- |")
hyperfine("cpu-*.json", 1, "{:,.2f}")

sweep = lines("sweep.jsonl")
points = defaultdict(list)
for p in sweep:
    points[(p["wl"], p["runner"], p["c"])].append(p)
order = ["nautra-invoke", "nautra-invoke-p3", "nautra-invoke-p2", "wasmtime-serve-fresh-timeout", "wasmtime-serve-fresh-keep-timeout",
         "nautra-invoke-notimeout", "nautra-invoke-p3-notimeout", "nautra-invoke-p2-notimeout", "wasmtime-serve-fresh", "wasmtime-serve-fresh-keep",
         "nautra-p", "wasmtime-serve-reuse", "crun", "runc", "docker-exec", "docker-run"]
for wl in ("echo", "hash"):
    print(f"\n## Throughput, {wl}: requests a second by concurrency\n")
    cs = sorted({c for (w, _, c) in points if w == wl})
    print("| Runner | " + " | ".join(f"c={c}" for c in cs) + " |")
    print("| --- |" + " --- |" * len(cs))
    for runner in order:
        row = [spread([p["rps"] for p in points[(wl, runner, c)]]) if points[(wl, runner, c)] else "" for c in cs]
        if any(row):
            print(f"| {runner} | " + " | ".join(row) + " |")
    print(f"\n## Best point and latency, {wl}\n")
    print("| Runner | best c | req/s at best c | p50 / p99 at best c (ms) | p50 / p99 at c=1 (ms) |")
    print("| --- | --- | --- | --- | --- |")
    for runner in order:
        mine = {c: points[(wl, runner, c)] for c in cs if points[(wl, runner, c)]}
        if not mine:
            continue
        best = max(mine, key=lambda c: statistics.median(p["rps"] for p in mine[c]))
        lat = lambda c: (f"{spread([p['p50_ms'] for p in mine[c]], '{:,.1f}')} / "
                         f"{spread([p['p99_ms'] for p in mine[c]], '{:,.1f}')}")
        print(f"| {runner} | {best} | {spread([p['rps'] for p in mine[best]])} | {lat(best)} | {lat(1) if 1 in mine else ''} |")

servers = defaultdict(dict)
for s in lines("servers.jsonl"):
    servers[(s["runner"], s["wl"])].update(s)
if servers:
    print("\n## Server memory (MiB): idle before the sweep, peak, and what it still held after it\n")
    print("| Runner | workload | idle | peak | after |\n| --- | --- | --- | --- | --- |")
    for (runner, wl), s in servers.items():
        print(f"| {runner} | {wl} | {s.get('idle_rss_mib', '')} | {s.get('peak_rss_mib', '')} | {s.get('rss_after_mib', '')} |")

cpu = defaultdict(list)
for u in lines("cpu-use.jsonl"):
    cpu[(u["runner"], u["wl"])].append(u)
if cpu:
    print("\n## CPU the server used at 32 requests at a time (cores; 3 rounds)\n")
    print("| Runner | workload | cores | req/s in those rounds |\n| --- | --- | --- | --- |")
    for (runner, wl), us in cpu.items():
        print(f"| {runner} | {wl} | {spread([u['cpu_pct'] / 100 for u in us], '{:,.1f}')} | {spread([u['rps'] for u in us])} |")

density = defaultdict(list)
for d in lines("density.jsonl"):
    density[d["kind"]].append(d)
if density:
    print("\n## 50 idle instances held open at once\n")
    print("| Runner | VM memory used (MiB) | all 50 started in (s) | repetitions |\n| --- | --- | --- | --- |")
    for kind, ds in density.items():
        print(f"| {kind} | {spread([d['used_mib'] for d in ds], '{:+,.0f}')} | {spread([d['up_s'] for d in ds], '{:,.2f}')} | {len(ds)} |")
