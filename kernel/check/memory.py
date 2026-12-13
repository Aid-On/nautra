#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
import random, re, subprocess, sys

take = re.compile(r"^(ld.*|st.*|prfm.*|b|bl|br|blr|ret|cbz|cbnz|tbz|tbnz|b\..*|adr|adrp|mrs|msr|svc|nop|hint|dmb|dsb|isb|yield|bti)$")
words = {}
for b in sys.argv[1:]:
    out = subprocess.run(["objdump", "-d", b], capture_output=True, text=True).stdout
    for line in out.splitlines():
        m = re.match(r"\s*[0-9a-f]+:\s+([0-9a-f]{8})\s+(\S+)\s*(.*)", line)
        if m and take.match(m.group(2)):
            words.setdefault(int(m.group(1), 16), m.group(2))

def near(rng):
    r = rng.random()
    if r < 0.6:
        return 98304 + rng.randrange(-4096, 4096) // 8 * 8
    if r < 0.8:
        return 98304 + rng.randrange(-4096, 4096)
    return rng.choice([0, 1, 8, 16, 255, 4096, -8, rng.getrandbits(16)])

lines = []
for word in sorted(words):
    rng = random.Random(word * 2654435761 + 20261213)
    for _ in range(3):
        state = [near(rng) for _ in range(31)] + [rng.getrandbits(4)] + [rng.getrandbits(64) for _ in range(64)] + [98304 + rng.randrange(-2048, 2048) // 16 * 16]
        base = word >> 5 & 31
        state.append(rng.choice([state[-1] if base == 31 else state[base], 0, 98304]))
        lines.append(" ".join(str(n - (1 << 64) if n >= (1 << 63) else n) for n in [word] + state))
sys.stdout.write("\n".join(lines) + "\n")
