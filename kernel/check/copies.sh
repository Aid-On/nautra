#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
nautra=$1
check=$2
words=$3
random='import random
pick = random.Random(3)
for _ in range(40000): print(pick.getrandbits(32))
for _ in range(20000): print(pick.getrandbits(32) & ~(10 << 25) & 0xffffffff | 4 << 25)'
said=$( (cut -d" " -f1 "$words" | uniq; python3 -c "$random") | "$nautra" run -m 1g -i "$check")
echo "$said" | tail -n 61
echo "$said" | tail -n 1 | grep -qE "^[0-9]{5,} instruction words, 0 copied"
