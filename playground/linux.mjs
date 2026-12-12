const KERNEL = "https://cdn.jsdelivr.net/npm/unkernel@0.3.0-261130-3ef745b/dist/unkernel.wasm";

const SUCCESS = 0, BADF = 8, AGAIN = 6, INVAL = 28, NOENT = 44, NOTDIR = 54, ROFS = 69;
const ENODEV = -19;
const CLOCK = 0, FD_READ = 1, FD_WRITE = 2;
const IRQ_CONSOLE = 1 << 1, IRQ_VSOCK = 1 << 6;

const never = () => new Promise(() => {});
const none = () => {};
const is = (v) => () => v;

const ABSENT = {
  wasm_driver_fb_init: is(-19n), wasm_driver_fb_mode: is(0), wasm_driver_fb_attach: is(ENODEV),
  wasm_driver_virtio_init: is(0), wasm_driver_virtio_features: is(0n), wasm_driver_virtio_set_features: is(0),
  wasm_driver_virtio_config: none, wasm_driver_virtio_status: none, wasm_driver_virtio_queue_max: is(0),
  wasm_driver_virtio_queue_set: is(ENODEV), wasm_driver_virtio_notify: none, wasm_driver_virtio_interrupt: is(0),
  wasm_driver_shm_init: is(ENODEV), wasm_driver_shm_request: is(0), wasm_driver_shm_reply: none,
  wasm_driver_shm_attach: none, wasm_driver_shm_detach: none,
  wasm_driver_net_init: is(-1n), wasm_driver_net_rx_len: is(0n), wasm_driver_net_recv: is(0n), wasm_driver_net_send: is(-1n),
  wasm_driver_input_init: is(-19n), wasm_driver_input_read: is(0n), wasm_driver_input_state: none,
  wasm_driver_sound_init: is(-19n), wasm_driver_sound_event: none, wasm_driver_sound_write: is(0n),
  wasm_driver_sound_capture_event: none, wasm_driver_sound_read: is(0n),
  wasm_driver_serial_init: is(ENODEV), wasm_driver_serial_set_signals: none, wasm_driver_serial_status: is(0),
  wasm_driver_serial_read: is(0), wasm_driver_serial_write: is(0), wasm_driver_serial_open: is(ENODEV),
  wasm_driver_serial_close: none, wasm_driver_serial_config: none,
  wasm_driver_usb_init: is(ENODEV), wasm_driver_usb_port: is(0), wasm_driver_usb_cancel: none, wasm_driver_usb_port_op: is(0),
  wasm_driver_usb_reap: is(0), wasm_driver_usb_changed: is(0), wasm_driver_usb_submit: is(ENODEV),
  wasm_driver_camera_init: is(-19n), wasm_driver_camera_frame: is(0n), wasm_driver_camera_stream: none,
  wasm_driver_bt_init: is(ENODEV), wasm_driver_bt_status: is(0), wasm_driver_bt_info: is(0), wasm_driver_bt_rx_len: is(0),
  wasm_driver_bt_recv: is(0), wasm_driver_bt_open: is(ENODEV), wasm_driver_bt_close: none, wasm_driver_bt_send: is(ENODEV),
};

const NO_VSOCK = {
  wasm_driver_vsock_init: is(ENODEV), wasm_driver_vsock_send: is(ENODEV), wasm_driver_vsock_rx_len: is(0),
  wasm_driver_vsock_recv: is(0), wasm_driver_vsock_keep: is(0),
};

export async function createLinux({ write, memoryMiB = 256, kernel = KERNEL, vsock = null }) {
  const module = await WebAssembly.compileStreaming(fetch(kernel));
  const section = (name) => {
    const found = WebAssembly.Module.customSections(module, name)[0];
    return found ? new Uint8Array(found) : null;
  };
  const initrd = section("unkernel.initrd");
  const cmdline = new TextDecoder().decode(section("unkernel.cmdline") ?? new Uint8Array());
  const args = [new TextEncoder().encode("vmlinux\0"), new TextEncoder().encode(cmdline + "\0")];
  const pages = Math.ceil((memoryMiB << 20) / 65536);
  const memory = new WebAssembly.Memory({ initial: pages, maximum: pages });
  const u8 = () => new Uint8Array(memory.buffer);
  const dv = () => new DataView(memory.buffer);
  const n = (v) => Number(v);
  const started = performance.now();
  const epoch = Date.now() * 1e6;
  const monotonic = () => BigInt(Math.round((performance.now() - started) * 1e6));
  const realtime = () => BigInt(epoch) + monotonic();

  const state = { ended: null, irq: 0, wake: null, resumers: new Map(), input: [], inputAt: 0, size: (40 << 16) | 120, files: new Map() };
  let resolveEnded;
  const ended = new Promise((r) => (resolveEnded = r));
  const finish = (code, why) => {
    if (state.ended) return;
    state.ended = { code, why };
    resolveEnded(state.ended);
  };
  const wake = () => {
    const w = state.wake;
    state.wake = null;
    if (w) w();
  };
  const raise = (bits) => {
    if (!state.irq) return;
    const at = state.irq >> 2;
    const words = new Uint32Array(memory.buffer);
    words[at] = (words[at] | bits) >>> 0;
    wake();
  };
  const irqPending = () => state.irq && new Uint32Array(memory.buffer)[state.irq >> 2] !== 0;

  const iovecs = (iovs, count) => {
    const d = dv();
    const out = [];
    for (let i = 0; i < count; i++) out.push([d.getUint32(iovs + 8 * i, true), d.getUint32(iovs + 8 * i + 4, true)]);
    return out;
  };
  const readInput = (p, len) => {
    let got = 0;
    while (got < len && state.input.length) {
      const head = state.input[0];
      const take = Math.min(len - got, head.length - state.inputAt);
      u8().set(head.subarray(state.inputAt, state.inputAt + take), p + got);
      got += take;
      state.inputAt += take;
      if (state.inputAt >= head.length) {
        state.input.shift();
        state.inputAt = 0;
      }
    }
    return got;
  };

  const wasi = {
    args_sizes_get(argc, size) {
      dv().setUint32(argc, args.length, true);
      dv().setUint32(size, args.reduce((s, a) => s + a.length, 0), true);
      return SUCCESS;
    },
    args_get(argv, buf) {
      let at = buf;
      args.forEach((a, i) => {
        dv().setUint32(argv + 4 * i, at, true);
        u8().set(a, at);
        at += a.length;
      });
      return SUCCESS;
    },
    clock_time_get(id, _precision, out) {
      if (id > 3) return INVAL;
      dv().setBigUint64(out, id === 0 ? realtime() : monotonic(), true);
      return SUCCESS;
    },
    random_get(buf, len) {
      for (let at = 0; at < len; at += 65536) crypto.getRandomValues(new Uint8Array(memory.buffer, buf + at, Math.min(65536, len - at)));
      return SUCCESS;
    },
    fd_write(fd, iovs, count, written) {
      if (fd !== 1 && fd !== 2) return BADF;
      let total = 0;
      for (const [p, len] of iovecs(iovs, count)) {
        if (len) write(u8().slice(p, p + len));
        total += len;
      }
      dv().setUint32(written, total, true);
      return SUCCESS;
    },
    fd_read(fd, iovs, count, read) {
      let total = 0;
      if (fd === 0) {
        for (const [p, len] of iovecs(iovs, count)) {
          const got = readInput(p, len);
          total += got;
          if (got < len) break;
        }
        if (!total && count) return AGAIN;
      } else {
        const f = state.files.get(fd);
        if (!f) return BADF;
        for (const [p, len] of iovecs(iovs, count)) {
          const take = Math.min(len, f.data.length - f.pos);
          u8().set(f.data.subarray(f.pos, f.pos + take), p);
          f.pos += take;
          total += take;
          if (take < len) break;
        }
      }
      dv().setUint32(read, total, true);
      return SUCCESS;
    },
    fd_close(fd) {
      return state.files.delete(fd) ? SUCCESS : BADF;
    },
    fd_filestat_get(fd, buf) {
      const f = state.files.get(fd);
      if (fd > 3 && !f) return BADF;
      const d = dv();
      for (let i = 0; i < 64; i += 8) d.setBigUint64(buf + i, 0n, true);
      d.setUint8(buf + 16, fd <= 2 ? 2 : fd === 3 ? 3 : 4);
      d.setBigUint64(buf + 24, 1n, true);
      if (f) d.setBigUint64(buf + 32, BigInt(f.data.length), true);
      return SUCCESS;
    },
    fd_prestat_get(fd, buf) {
      if (fd !== 3) return BADF;
      dv().setUint32(buf, 0, true);
      dv().setUint32(buf + 4, 1, true);
      return SUCCESS;
    },
    path_open(dirfd, _dirflags, path, length, oflags, _rb, _ri, _fdflags, opened) {
      if (dirfd !== 3) return BADF;
      if (oflags & 9) return ROFS;
      const name = new TextDecoder().decode(u8().slice(path, path + length)).replace(/^[/.]+/, "");
      if (name !== "initrd" || !initrd) return NOENT;
      if (oflags & 2) return NOTDIR;
      let fd = 4;
      while (state.files.has(fd)) fd++;
      state.files.set(fd, { data: initrd, pos: 0 });
      dv().setUint32(opened, fd, true);
      return SUCCESS;
    },
    poll_oneoff: new WebAssembly.Suspending((inp, out, count, events) => {
      if (state.ended) return never();
      if (count < 1 || count > 1024) return INVAL;
      const d = dv();
      const subs = [];
      for (let i = 0; i < count; i++) {
        const b = inp + 48 * i;
        const tag = d.getUint8(b + 8);
        const which = d.getUint32(b + 16, true);
        let deadline = 0n;
        if (tag === CLOCK) {
          const timeout = d.getBigUint64(b + 24, true);
          const absolute = d.getUint16(b + 40, true) & 1;
          deadline = absolute ? timeout : (which === 0 ? realtime() : monotonic()) + timeout;
        }
        subs.push({ userdata: d.getBigUint64(b, true), tag, which, deadline });
      }
      const ready = () => {
        const evs = [];
        for (const s of subs) {
          if (s.tag === CLOCK) {
            if ((s.which === 0 ? realtime() : monotonic()) >= s.deadline) evs.push([s.userdata, 0, s.tag]);
          } else if (s.tag === FD_READ && s.which === 0) {
            if (state.input.length) evs.push([s.userdata, 0, s.tag]);
          } else if (s.tag === FD_WRITE && (s.which === 1 || s.which === 2)) evs.push([s.userdata, 0, s.tag]);
          else evs.push([s.userdata, BADF, s.tag]);
        }
        return evs;
      };
      const put = (evs) => {
        const o = dv();
        evs.forEach(([userdata, error, tag], i) => {
          const b = out + 32 * i;
          for (let j = 0; j < 32; j += 8) o.setBigUint64(b + j, 0n, true);
          o.setBigUint64(b, userdata, true);
          o.setUint16(b + 8, error, true);
          o.setUint8(b + 10, tag);
        });
        o.setUint32(events, evs.length, true);
        return SUCCESS;
      };
      const now = ready();
      if (now.length || irqPending()) return put(now);
      let wait = Infinity;
      for (const s of subs) if (s.tag === CLOCK) wait = Math.min(wait, Number(s.deadline - (s.which === 0 ? realtime() : monotonic())) / 1e6);
      return new Promise((resolve) => {
        let timer = null;
        const done = () => {
          if (timer !== null) clearTimeout(timer);
          state.wake = null;
          if (state.ended) return;
          resolve(put(ready()));
        };
        state.wake = done;
        timer = setTimeout(done, Math.max(0, Math.min(wait, 60000)));
      });
    }),
    sched_yield: new WebAssembly.Suspending(() => (state.ended ? never() : new Promise((r) => setTimeout(() => r(SUCCESS), 0)))),
    proc_exit: new WebAssembly.Suspending((code) => {
      finish(code, "exit");
      return never();
    }),
  };

  let exports = null;
  let retFromFork = null;
  const unkernel = {
    wasm_switch_to: new WebAssembly.Suspending((prev, next, isNew, prevDead) => {
      if (state.ended) return never();
      const parked = prevDead ? never() : new Promise((r) => state.resumers.set(prev, r));
      if (isNew) {
        state.resumers.delete(next);
        queueMicrotask(() => retFromFork(prev, next).then(() => finish(254, "a task returned"), (e) => finish(254, String(e))));
      } else {
        const resume = state.resumers.get(next);
        if (!resume) finish(254, `switch to an unknown task 0x${next.toString(16)}`);
        else {
          state.resumers.delete(next);
          resume(prev);
        }
      }
      return parked;
    }),
    wasm_stack_drop(task) {
      state.resumers.delete(task);
    },
    wasm_snapshot_point: () => 0,
    wasm_dump_stacktrace(buf, max) {
      if (max > 0n) u8()[n(buf)] = 0;
    },
    wasm_init_flag() {
      const flag = exports?.__wasm_init_memory_flag;
      return flag instanceof WebAssembly.Global ? BigInt(flag.value) : 0n;
    },
    wasm_cpu_count: () => 1,
    wasm_cpu_start: () => ENODEV,
    wasm_driver_console_size: () => state.size,
    wasm_driver_block_info: () => ENODEV,
    wasm_driver_block_submit: () => ENODEV,
    wasm_driver_block_reap: () => 0n,
    kw_host_jit_caps: () => 0,
    kw_host_jit_compile: () => -1,
    kw_host_jit_free() {},
    ...ABSENT,
    ...(vsock ? vsock.imports({ memory, raise: () => raise(IRQ_VSOCK) }) : NO_VSOCK),
  };

  const instance = await WebAssembly.instantiate(module, { env: { memory }, unkernel, wasi_snapshot_preview1: wasi });
  exports = instance.exports;
  state.irq = Number(exports.wasm_host_irqs.value);
  retFromFork = WebAssembly.promising(exports.ret_from_fork);
  WebAssembly.promising(exports._start)().then(() => finish(254, "_start returned"), (e) => finish(254, String(e)));

  return {
    ended,
    write(data) {
      const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
      if (!bytes.length) return;
      state.input.push(bytes);
      raise(IRQ_CONSOLE);
    },
    resize(cols, rows) {
      const size = ((Math.min(rows, 65535) << 16) | Math.min(cols, 65535)) >>> 0;
      if (!cols || !rows || size === state.size) return;
      state.size = size;
      raise(IRQ_CONSOLE);
    },
    stop() {
      finish(0, "stopped");
      wake();
    },
  };
}
