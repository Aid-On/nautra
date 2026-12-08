# SPDX-License-Identifier: Apache-2.0
"""Prints the table of a results folder: the median of every boot of a
variant, with the lowest and highest in brackets.

  python3 summarize.py RESULTS_DIR
"""

import json
import statistics
import sys

COLUMNS = [
    ("first_response_ms", "Launch to first 200 (ms)", 1),
    ("pid1_guest_ms", "Kernel start to pid 1, guest clock (ms)", 1),
    ("pid1_seen_host_ms", "Launch to pid 1's first line (ms)", 1),
    ("listening_seen_host_ms", "Launch to \"listening\" line (ms)", 1),
    ("guest_rss_kib", "Workload RSS in guest, idle (MiB)", 1024),
    ("pid1_rss_kib", "pid 1 RSS in guest (MiB)", 1024),
    ("guest_used_kib", "Guest memory in use (MiB)", 1024),
    ("qemu_rss_kib", "QEMU RSS on host (MiB)", 1024),
    ("host_rss_kib", "nautra RSS on host, no VM (MiB)", 1024),
]


def fmt(values, scale):
    values = [v / scale for v in values]
    digits = 1
    return f"{statistics.median(values):.{digits}f} ({min(values):.{digits}f}..{max(values):.{digits}f})"


def main():
    rows = [json.loads(line) for line in open(f"{sys.argv[1]}/runs.jsonl")]
    names = list(dict.fromkeys(r["variant"] for r in rows))
    print("| | " + " | ".join(names) + " |")
    print("| --- |" + " --- |" * len(names))
    print("| Boots answered | " + " | ".join(f"{sum(1 for r in rows if r['variant'] == n and r['first_response_ms'] is not None)} of {sum(1 for r in rows if r['variant'] == n)}" for n in names) + " |")
    for key, label, scale in COLUMNS:
        cells = []
        for n in names:
            values = [r[key] for r in rows if r["variant"] == n and r.get(key) is not None]
            cells.append(fmt(values, scale) if values else "")
        print(f"| {label} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
