# SPDX-License-Identifier: Apache-2.0
import ctypes, mmap, random, subprocess, sys, threading


def tried(name, work):
    try:
        print(name, work(), flush=True)
    except Exception as error:
        print(name, type(error).__name__, error, flush=True)


def maps():
    for _ in range(1000):
        mmap.mmap(-1, 1 << 20).close()
    return "given back 1000 times"


def blocks():
    total = 0
    for _ in range(40):
        total += len(bytes(32 << 20))
    return total >> 20


def threads():
    ran = []
    for _ in range(15):
        group = [threading.Thread(target=ran.append, args=(1,)) for _ in range(10)]
        [t.start() for t in group]
        [t.join() for t in group]
    return len(ran)


def mixed():
    c = ctypes.CDLL(None, use_errno=True)
    c.mmap.restype = c.mremap.restype = ctypes.c_void_p
    c.mmap.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_long]
    c.munmap.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
    c.mremap.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_size_t, ctypes.c_int]
    page = 4096
    rng = random.Random(7)
    held = []
    wrong = 0

    def stamp(at, pages, mark):
        for k in range(pages):
            ctypes.c_uint64.from_address(at + k * page + 8).value = mark * 1000003 + k

    def kept(at, pages, mark):
        return all(ctypes.c_uint64.from_address(at + k * page + 8).value == mark * 1000003 + k for k in range(pages))

    def clean(at, first, pages):
        return all(ctypes.c_uint64.from_address(at + k * page + 8).value == 0 for k in range(first, pages))

    for turn in range(1, 3001):
        pick = rng.random()
        if pick < 0.45 or not held:
            pages = rng.randrange(1, 120)
            at = c.mmap(None, pages * page, 3, 0x22, -1, 0)
            if at == ctypes.c_void_p(-1).value:
                return f"no room at turn {turn}"
            wrong += not clean(at, 0, pages)
        else:
            at, pages, mark = held.pop(rng.randrange(len(held)))
            wrong += not kept(at, pages, mark)
            if pick < 0.75 or len(held) > 60:
                c.munmap(at, pages * page)
                continue
            if pick < 0.9:
                more = rng.randrange(1, 160)
                moved = c.mremap(at, pages * page, more * page, 1)
                if moved == ctypes.c_void_p(-1).value:
                    return f"no room at turn {turn}"
                wrong += not kept(moved, min(pages, more), mark) or not clean(moved, pages, more)
                at, pages = moved, more
            elif pages > 2:
                cut = rng.randrange(1, pages - 1)
                c.munmap(at + cut * page, page)
                stamp(at, cut, turn)
                held.append((at, cut, turn))
                at, pages, turn = at + (cut + 1) * page, pages - cut - 1, turn + 5000
            elif c.mmap(at, pages * page, 3, 0x32, -1, 0) != at:
                return "a fixed place was not given"
            else:
                wrong += not clean(at, 0, pages)
        stamp(at, pages, turn)
        held.append((at, pages, turn))
    wrong += sum(not kept(*one) for one in held)
    return f"{wrong} wrong"


def children():
    said = [subprocess.run(["echo", str(k)], capture_output=True, text=True).stdout.strip() for k in range(8)]
    return " ".join(said)


tried("maps", maps)
tried("blocks", blocks)
tried("threads", threads)
tried("mixed", mixed)
tried("children", children)
