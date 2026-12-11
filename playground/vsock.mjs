const HOST_CID = 2n;
const HEADER = 44;
const BUF_ALLOC = 262144;
const STREAM = 1;
const REQUEST = 1, RESPONSE = 2, RST = 3, SHUTDOWN = 4, RW = 5, CREDIT_UPDATE = 6, CREDIT_REQUEST = 7;
const SHUT_RCV = 1, SHUT_SEND = 2;
const MAX_CONNS = 16;

function header(bytes) {
  const d = new DataView(bytes.buffer, bytes.byteOffset, HEADER);
  return {
    srcCid: d.getBigUint64(0, true), dstCid: d.getBigUint64(8, true),
    srcPort: d.getUint32(16, true), dstPort: d.getUint32(20, true), len: d.getUint32(24, true),
    type: d.getUint16(28, true), op: d.getUint16(30, true), flags: d.getUint32(32, true),
    bufAlloc: d.getUint32(36, true), fwdCnt: d.getUint32(40, true),
  };
}

export function createVsock(listeners) {
  const toGuest = [];
  const conns = new Map();
  let guestCid = 3n;
  let maxPayload = 16384;
  let raise = () => {};
  let closed = false;

  const queue = (pkt) => {
    if (closed) return;
    toGuest.push(pkt);
    raise();
  };
  const packet = (local, remote, op, flags, payload, fwdCnt) => {
    const pkt = new Uint8Array(HEADER + payload.length);
    const d = new DataView(pkt.buffer);
    d.setBigUint64(0, HOST_CID, true);
    d.setBigUint64(8, guestCid, true);
    d.setUint32(16, local, true);
    d.setUint32(20, remote, true);
    d.setUint32(24, payload.length, true);
    d.setUint16(28, STREAM, true);
    d.setUint16(30, op, true);
    d.setUint32(32, flags, true);
    d.setUint32(36, BUF_ALLOC, true);
    d.setUint32(40, fwdCnt, true);
    pkt.set(payload, HEADER);
    return pkt;
  };
  const rst = (h) => queue(packet(h.dstPort, h.srcPort, RST, 0, new Uint8Array(), 0));

  class Conn {
    constructor(h) {
      this.key = `${h.dstPort}:${h.srcPort}`;
      this.local = h.dstPort;
      this.remote = h.srcPort;
      this.peerAlloc = h.bufAlloc;
      this.peerFwd = h.fwdCnt;
      this.txCnt = 0;
      this.fwdCnt = 0;
      this.sentFwd = 0;
      this.chunks = [];
      this.eof = false;
      this.done = false;
      this.readers = [];
      this.writers = [];
    }
    send(op, flags = 0, payload = new Uint8Array()) {
      this.sentFwd = this.fwdCnt;
      queue(packet(this.local, this.remote, op, flags, payload, this.fwdCnt));
    }
    credit() {
      return this.peerAlloc - ((this.txCnt - this.peerFwd) >>> 0);
    }
    wakeReaders() {
      for (const r of this.readers.splice(0)) r();
    }
    wakeWriters() {
      for (const w of this.writers.splice(0)) w();
    }
    finish() {
      if (this.done) return;
      this.done = true;
      this.eof = true;
      conns.delete(this.key);
      this.wakeReaders();
      this.wakeWriters();
    }
    async read() {
      while (!this.chunks.length && !this.eof) await new Promise((r) => this.readers.push(r));
      if (!this.chunks.length) return null;
      const chunk = this.chunks.shift();
      this.fwdCnt = (this.fwdCnt + chunk.length) >>> 0;
      if (((this.fwdCnt - this.sentFwd) >>> 0) >= BUF_ALLOC / 2 && !this.done) this.send(CREDIT_UPDATE);
      return chunk;
    }
    async write(bytes) {
      let at = 0;
      while (at < bytes.length) {
        if (this.done) throw new Error("the guest closed the connection");
        const room = Math.min(this.credit(), maxPayload);
        if (room <= 0) {
          this.send(CREDIT_REQUEST);
          await new Promise((w) => this.writers.push(w));
          continue;
        }
        const piece = bytes.subarray(at, at + room);
        this.txCnt = (this.txCnt + piece.length) >>> 0;
        this.send(RW, 0, piece);
        at += piece.length;
      }
    }
    close() {
      if (this.done) return;
      this.send(SHUTDOWN, SHUT_RCV | SHUT_SEND);
    }
    take(h, payload) {
      this.peerAlloc = h.bufAlloc;
      this.peerFwd = h.fwdCnt;
      this.wakeWriters();
      if (h.op === RW) {
        if (payload.length) this.chunks.push(payload);
        this.wakeReaders();
      } else if (h.op === SHUTDOWN) {
        if (h.flags & SHUT_SEND) {
          this.eof = true;
          this.wakeReaders();
        }
        if ((h.flags & (SHUT_SEND | SHUT_RCV)) === (SHUT_SEND | SHUT_RCV)) {
          this.send(RST);
          this.finish();
        }
      } else if (h.op === RST) this.finish();
      else if (h.op === CREDIT_REQUEST) this.send(CREDIT_UPDATE);
      else if (h.op !== CREDIT_UPDATE) {
        this.send(RST);
        this.finish();
      }
    }
  }

  const fromGuest = (pkt) => {
    if (pkt.length < HEADER) return;
    const h = header(pkt);
    if (h.dstCid !== HOST_CID || h.len !== pkt.length - HEADER) return;
    if (h.type !== STREAM) return rst(h);
    const existing = conns.get(`${h.dstPort}:${h.srcPort}`);
    if (existing) {
      if (h.op === REQUEST) {
        existing.send(RST);
        existing.finish();
      } else existing.take(h, pkt.slice(HEADER));
      return;
    }
    if (h.op !== REQUEST) {
      if (h.op !== RST) rst(h);
      return;
    }
    const listener = listeners[h.dstPort];
    if (!listener || closed || conns.size >= MAX_CONNS) return rst(h);
    const conn = new Conn(h);
    conns.set(conn.key, conn);
    conn.send(RESPONSE);
    Promise.resolve()
      .then(() => listener(conn))
      .catch(() => {})
      .finally(() => conn.close());
  };

  return {
    shutdown() {
      closed = true;
      for (const c of [...conns.values()]) c.finish();
    },
    imports({ memory, raise: r }) {
      raise = r;
      const u8 = () => new Uint8Array(memory.buffer);
      return {
        wasm_driver_vsock_init(cid, rxMax) {
          guestCid = BigInt(cid >>> 0);
          if (rxMax > HEADER) maxPayload = Math.min(rxMax - HEADER, 65536);
          return 0;
        },
        wasm_driver_vsock_send(hdr, data, len) {
          const pkt = new Uint8Array(HEADER + len);
          pkt.set(u8().subarray(Number(hdr), Number(hdr) + HEADER), 0);
          if (len > 0) pkt.set(u8().subarray(Number(data), Number(data) + len), HEADER);
          fromGuest(pkt);
          return 0;
        },
        wasm_driver_vsock_rx_len: () => (toGuest.length ? toGuest[0].length : 0),
        wasm_driver_vsock_recv(buf, max) {
          const pkt = toGuest.shift();
          if (!pkt) return 0;
          if (buf !== 0n) u8().set(pkt.subarray(0, Math.min(pkt.length, max)), Number(buf));
          return pkt.length;
        },
        wasm_driver_vsock_keep: () => 0,
      };
    },
  };
}
