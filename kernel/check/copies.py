#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
import pathlib, re, sys

source = {path: path.read_text() for path in sorted((pathlib.Path(__file__).resolve().parent.parent / "src").glob("*.almd"))}
changing = {name: {0} for name in "put_u8 put_u16_le put_u32_le put_i64_le copy_from append append_bytes".split()}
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
                        if re.match(r"if .* then (?!.*\belse\b)", line.strip()) and any(re.search(rf"\b{given[at]}\b", other) for k, other in enumerate(given) if k != at):
                            yield number, line.strip()
                        elif any(re.search(rf"\bbytes\.len\({given[at]}\)", other) for k, other in enumerate(given) if k != at):
                            yield number, line.strip()


def circles(texts):
    bodies = {}
    for path, text in texts.items():
        for part in re.split(r"(?m)^(?=(?:effect |local )?fn |test )", text)[1:]:
            named = re.match(r"(?:effect |local )?fn (\w+)\(([^\n]*)\) ->", part)
            if named and re.search(r"(^|, )mut ", named[2]):
                bodies[(path.stem, named[1])] = part[named.end():]
    calls = {at: {(m[1] or at[0], m[2]) for m in re.finditer(r"(?:\b(\w+)\.)?\b(\w+)\(", body)} & set(bodies) for at, body in bodies.items()}
    for start in sorted(bodies):
        seen, waiting = set(), [at for at in calls[start] if at != start]
        while waiting:
            at = waiting.pop()
            if at not in seen:
                seen.add(at)
                waiting += calls[at]
        if start in seen:
            yield f"{start[0]}.{start[1]}"


def captured(text):
    for part in re.split(r"(?m)^(?=(?:effect |local )?fn |test )", text)[1:]:
        named = re.match(r"(?:effect |local )?fn (\w+)\(([^\n]*)\) ->", part)
        changed = re.findall(r"mut (\w+):", named[2]) if named else []
        for start in re.finditer(r"(?:\w\(|, |= )\((?:\w+(?:: \w+)?(?:, )?)*\) =>|(?:\w\(|, )\(\([^()]*\)\) =>", part) if changed else []:
            depth, at = 0, start.end()
            while at < len(part) and depth >= 0 and not (part[at] == "\n" and depth == 0):
                depth += {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(part[at], 0)
                at += 1
            if any(re.search(rf"\b{name}\b", part[start.end() : at]) for name in changed):
                yield named[1]


if list(captured("fn f(mut m: Bytes) -> Bool =\n  list.any([1], (a) => user.fits(m, a))\n")) != ["f"]:
    sys.exit("the check no longer sees a function that keeps what it changes")
if len(list(copies("    if n > 0 then bytes.put_i64_le(m, a2, user.long(m, a2) + n)"))) != 1:
    sys.exit("the check no longer sees a change that reads what it changes")
planted = list(copies("  let sp = push_bytes(m, bytes.len(m) - 16, b)"))
if len(planted) != 1:
    sys.exit("the check no longer sees a planted copy")
planted = list(circles({pathlib.Path("a.almd"): "fn one(mut m: Bytes, k: Int) -> Int = b.two(m, k)\n", pathlib.Path("b.almd"): "fn two(mut m: Bytes, k: Int) -> Int = a.one(m, k - 1)\n"}))
if planted != ["a.one", "b.two"]:
    sys.exit("the check no longer sees two functions that call each other")
found = [f"{name} changes its argument and is called again by what it calls" for name in circles(source)]
found += [f"{path.name}: {name} changes what a function it makes keeps" for path, text in source.items() for name in captured(text)]
found += [f"{path.name}:{number}: {line[:140]}" for path, text in source.items() for number, line in copies(text)]
print("\n".join(found) or f"no call copies what it changes, in {len(source)} files")
sys.exit(1 if found else 0)
