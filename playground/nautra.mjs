const SUCCESS = 0, BADF = 8, NOENT = 44, INVAL = 28;
const PAYLOAD = 12;
const enc = new TextEncoder();

class Exit extends Error {
  constructor(code) {
    super(`exit ${code}`);
    this.code = code;
  }
}

function pipe() {
  const chunks = [];
  let ended = false;
  let wake = null;
  const poke = () => {
    const w = wake;
    wake = null;
    if (w) w();
  };
  return {
    push(bytes) {
      if (!ended && bytes.length) chunks.push(bytes);
      poke();
    },
    end() {
      ended = true;
      poke();
    },
    get waiting() {
      return chunks.reduce((n, c) => n + c.length, 0);
    },
    get ended() {
      return ended && chunks.length === 0;
    },
    take(most) {
      const out = [];
      let n = 0;
      while (chunks.length && n < most) {
        const c = chunks[0];
        const k = Math.min(c.length, most - n);
        out.push(c.subarray(0, k));
        n += k;
        if (k === c.length) chunks.shift();
        else chunks[0] = c.subarray(k);
      }
      const all = new Uint8Array(n);
      let at = 0;
      for (const c of out) {
        all.set(c, at);
        at += c.length;
      }
      return all;
    },
    async read() {
      while (!chunks.length && !ended) await new Promise((r) => (wake = r));
      return chunks.length ? this.take(Infinity) : null;
    },
    until() {
      return chunks.length || ended ? Promise.resolve() : new Promise((r) => (wake = r));
    },
  };
}

export async function createLinux({ write, layers, args, names = [], connect, kernel = "kernel.wasm", memoryMiB = 64 }) {
  const module = await WebAssembly.compileStreaming(fetch(kernel));
  const files = new Map(layers.map((l) => [l.name, l.data]));
  const argv = ["nautra_kernel", ...layers.flatMap((l) => ["--layer", `/layers/${l.name}`]), "--memory", String(memoryMiB), ...names.flatMap((n) => ["--name", n]), "--", ...args];
  const open = new Map();
  let nextFd = 4;
  const stdin = pipe();
  let gave = false;
  const conns = new Map();
  let nextConn = 1;
  let memory = null;
  const u8 = () => new Uint8Array(memory.buffer);
  const dv = () => new DataView(memory.buffer);
  const block = (handle) => ({ base: handle + PAYLOAD, len: dv().getUint32(handle + 4, true) });
  const text = (ptr, len) => new TextDecoder().decode(u8().subarray(ptr, ptr + len));
  const iovs = (ptr, n) => Array.from({ length: n }, (_, k) => [dv().getUint32(ptr + k * 8, true), dv().getUint32(ptr + k * 8 + 4, true)]);
  const putStrings = (list, ptrs, buf) => {
    let at = buf;
    list.forEach((s, k) => {
      const b = enc.encode(s + "\0");
      dv().setUint32(ptrs + k * 4, at, true);
      u8().set(b, at);
      at += b.length;
    });
    return SUCCESS;
  };
  const sizes = (list, count, size) => {
    dv().setUint32(count, list.length, true);
    dv().setUint32(size, list.reduce((n, s) => n + enc.encode(s).length + 1, 0), true);
    return SUCCESS;
  };
  const filestat = (buf, size) => {
    u8().fill(0, buf, buf + 64);
    dv().setUint8(buf + 16, 4);
    dv().setBigUint64(buf + 24, 1n, true);
    dv().setBigUint64(buf + 32, BigInt(size), true);
    return SUCCESS;
  };
  const lookup = (path) => files.get(path.replace(/^\/?layers\/?/, "").replace(/^\//, ""));
  const toTerminal = (bytes) => write(new TextDecoder().decode(bytes).replace(/\r?\n/g, "\r\n"));
  const env = [];

  const wasi = {
    args_sizes_get: (c, s) => sizes(argv, c, s),
    args_get: (p, b) => putStrings(argv, p, b),
    environ_sizes_get: (c, s) => sizes(env, c, s),
    environ_get: (p, b) => putStrings(env, p, b),
    clock_time_get: (id, _precision, out) => {
      const ns = id === 0 ? BigInt(Date.now()) * 1000000n : BigInt(Math.round(performance.now() * 1e6));
      dv().setBigUint64(out, ns, true);
      return SUCCESS;
    },
    random_get: (buf, len) => {
      crypto.getRandomValues(u8().subarray(buf, buf + len));
      return SUCCESS;
    },
    proc_exit: (code) => {
      throw new Exit(code);
    },
    fd_prestat_get: (fd, buf) => {
      if (fd !== 3) return BADF;
      dv().setUint8(buf, 0);
      dv().setUint32(buf + 4, enc.encode("/layers").length, true);
      return SUCCESS;
    },
    fd_prestat_dir_name: (fd, buf, len) => {
      if (fd !== 3) return BADF;
      u8().set(enc.encode("/layers").subarray(0, len), buf);
      return SUCCESS;
    },
    path_open: (_dirfd, _dirflags, path, len, _oflags, _rights, _inherit, _fdflags, out) => {
      const data = lookup(text(path, len));
      if (!data) return NOENT;
      const fd = nextFd++;
      open.set(fd, { data, at: 0 });
      dv().setUint32(out, fd, true);
      return SUCCESS;
    },
    path_filestat_get: (_fd, _flags, path, len, buf) => {
      const data = lookup(text(path, len));
      return data ? filestat(buf, data.length) : NOENT;
    },
    fd_filestat_get: (fd, buf) => {
      const f = open.get(fd);
      return f ? filestat(buf, f.data.length) : BADF;
    },
    fd_close: (fd) => (open.delete(fd) ? SUCCESS : SUCCESS),
    fd_write: (fd, ptr, n, out) => {
      let total = 0;
      for (const [base, len] of iovs(ptr, n)) {
        if (fd === 1 || fd === 2) toTerminal(u8().slice(base, base + len));
        total += len;
      }
      dv().setUint32(out, total, true);
      return SUCCESS;
    },
    fd_read: new WebAssembly.Suspending(async (fd, ptr, n, out) => {
      let total = 0;
      if (fd === 0) {
        if (!stdin.waiting && gave) {
          gave = false;
          dv().setUint32(out, 0, true);
          return SUCCESS;
        }
        await stdin.until();
        for (const [base, len] of iovs(ptr, n)) {
          const got = stdin.take(len);
          u8().set(got, base);
          total += got.length;
          if (got.length < len) break;
        }
        gave = total > 0;
      } else {
        const f = open.get(fd);
        if (!f) return BADF;
        for (const [base, len] of iovs(ptr, n)) {
          const got = f.data.subarray(f.at, f.at + len);
          u8().set(got, base);
          f.at += got.length;
          total += got.length;
          if (got.length < len) break;
        }
      }
      dv().setUint32(out, total, true);
      return SUCCESS;
    }),
  };

  const nautra_kernel = {
    exit: (code) => {
      throw new Exit(Number(code));
    },
    load: () => -1n,
    enter: () => -1n,
    clear: () => 0n,
    drop: () => 0n,
    net_trust: () => 0n,
    net_open: (namePtr, port) => {
      const { base, len } = block(namePtr);
      const name = text(base, len);
      const fromGuest = pipe();
      const toGuest = pipe();
      const id = nextConn++;
      conns.set(id, { fromGuest, toGuest });
      connect({ name, port: Number(port), read: () => fromGuest.read(), write: async (b) => toGuest.push(b) }).finally(() => toGuest.end());
      return BigInt(id);
    },
    net_send: (id, m, at, count) => {
      const c = conns.get(Number(id));
      if (!c) return -9n;
      const { base } = block(m);
      c.fromGuest.push(u8().slice(base + Number(at), base + Number(at) + Number(count)));
      return count;
    },
    net_recv: new WebAssembly.Suspending(async (id, m, at, count, wait) => {
      const c = conns.get(Number(id));
      if (!c) return -9n;
      if (!c.toGuest.waiting && !c.toGuest.ended) {
        if (wait === 0n) return -11n;
        await c.toGuest.until();
      }
      const got = c.toGuest.take(Number(count));
      const { base } = block(m);
      u8().set(got, base + Number(at));
      return BigInt(got.length);
    }),
    net_ready: (id) => {
      const c = conns.get(Number(id));
      if (!c) return 8n;
      return BigInt((c.toGuest.waiting || c.toGuest.ended ? 1 : 0) | 4 | (c.toGuest.ended ? 16 : 0));
    },
    net_wait: new WebAssembly.Suspending(async (ms) => {
      const any = [...conns.values()].map((c) => c.toGuest.until());
      const limit = ms < 0n ? [] : [new Promise((r) => setTimeout(r, Number(ms)))];
      await Promise.race([...any, ...limit]);
      return 1n;
    }),
    net_close: (id) => {
      const c = conns.get(Number(id));
      if (c) c.fromGuest.end();
      conns.delete(Number(id));
      return 0n;
    },
  };

  const instance = await WebAssembly.instantiate(module, { wasi_snapshot_preview1: wasi, nautra_kernel });
  memory = instance.exports.memory;
  let line = "";
  let ended = false;
  const done = WebAssembly.promising(instance.exports._start)()
    .then(() => 0, (e) => (e instanceof Exit ? e.code : (write(`\r\nnautra: ${e?.message ?? e}\r\n`), 125)))
    .then((code) => {
      ended = true;
      return code;
    });
  return {
    done,
    write(data) {
      if (ended) return;
      for (const ch of data) {
        if (ch === "\r" || ch === "\n") {
          write("\r\n");
          stdin.push(enc.encode(line + "\n"));
          line = "";
        } else if (ch === "\x7f" || ch === "\b") {
          if (line) {
            line = line.slice(0, -1);
            write("\b \b");
          }
        } else if (ch === "\x04") {
          stdin.end();
        } else if (ch >= " ") {
          line += ch;
          write(ch);
        }
      }
    },
    resize() {},
    stop() {
      ended = true;
      stdin.end();
    },
  };
}
