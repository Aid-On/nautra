# SPDX-License-Identifier: Apache-2.0
import math, struct, hashlib, json, random, time, threading
u = lambda b: struct.unpack("<d", struct.pack("<Q", b))[0]
h = lambda x: struct.pack("<d", x).hex()
nans = [u(b) for b in (0x7ff8000000000000, 0xfff8000000000000, 0x7ff8000000000123, 0xfff8abcdef012345, 0x7ff0000000000001, 0xfff4000000000777)]
inf = float("inf")
made = [inf - inf, inf * 0.0, -inf + inf, 0.0 * -inf, math.fmod(5.0, inf), math.copysign(inf - inf, -1.0)]
print([h(x) for x in made])
print([h(x) for x in nans])
sums = hashlib.sha256()
every = nans + made + [0.0, -0.0, 1.5, -2.25, inf, -inf, 5e-324, 1.7976931348623157e308]
for turn in range(60):
    for a in every:
        for b in every:
            for x in (a + b, a - b, a * b, -a, abs(b), min(a, b), max(a, b), a / b if b else a):
                sums.update(struct.pack("<d", x))
            sums.update(bytes([a < b, a == b, a <= b, a != b]))
print("ops", sums.hexdigest())
f = hashlib.sha256()
for a in every[:-1]:
    f.update(struct.pack("<f", a)); f.update(struct.pack("<e", a) if abs(a) < 60000 or a != a or a in (inf, -inf) else b"")
for b in (0x7fc00000, 0xffc00001, 0x7f800001, 0xffa00123): f.update(struct.pack("<d", struct.unpack("<f", struct.pack("<I", b))[0]))
print("narrow", f.hexdigest())
r = random.Random(7); t = 0.0; m = hashlib.sha256()
for k in range(60000):
    x = r.uniform(-50, 50)
    t += math.sin(x) * math.exp(x / 20) + math.sqrt(abs(x)) + math.log1p(abs(x)) + math.atan2(x, t + 1) + math.pow(abs(x), 0.37) + math.fma(x, t, 1e-9) * 1e-12
    if k % 500 == 0: m.update(h(t).encode())
print("math", h(t), m.hexdigest())
print("json", hashlib.sha256(json.dumps([r.random() for _ in range(20000)]).encode()).hexdigest())
log = []
def w(k):
    for i in range(40000): log.append(k)
ts = [threading.Thread(target=w, args=(k,)) for k in range(3)]
[x.start() for x in ts]; [x.join() for x in ts]
print("threads", hashlib.sha256(bytes(log)).hexdigest(), time.time(), {"a", "b", "c", "d"})
