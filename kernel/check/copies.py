#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
import pathlib, re, sys

source = {path: path.read_text() for path in sorted((pathlib.Path(__file__).resolve().parent.parent / "src").glob("*.almd"))}
changing = {}
for path, text in source.items():
    for name, params in re.findall(r"^(?:effect )?fn (\w+)\(([^\n]*)\) ->", text, re.M):
        for at, param in enumerate(params.split(", ")):
            if param.startswith("mut "):
                changing.setdefault(name, set()).add(at)


def arguments(line, start):
    depth, at, found = 1, start, [""]
    while at < len(line) and depth:
        c = line[at]
        depth += {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(c, 0)
        if depth == 1 and c == ",":
            found.append("")
        elif depth:
            found[-1] += c
        at += 1
    return [a.strip() for a in found]


def copies(text):
    for number, line in enumerate(text.split("\n"), 1):
        if re.match(r"(effect )?fn ", line) and "= " not in line:
            continue
        for call in re.finditer(r"(?:\b\w+\.)?\b(\w+)\(", line):
            if call[1] in changing and not line[: call.start()].endswith("fn "):
                given = arguments(line, call.end())
                for at in changing[call[1]]:
                    if at < len(given) and re.fullmatch(r"\w+", given[at]):
                        if any(re.search(rf"\bbytes\.len\({given[at]}\)", other) for k, other in enumerate(given) if k != at):
                            yield number, line.strip()


planted = list(copies("  let sp = push_bytes(m, bytes.len(m) - 16, b)"))
if len(planted) != 1:
    sys.exit("the check no longer sees a planted copy")
found = [f"{path.name}:{number}: {line[:140]}" for path, text in source.items() for number, line in copies(text)]
print("\n".join(found) or f"no call reads the length of what it changes, in {len(source)} files")
sys.exit(1 if found else 0)
