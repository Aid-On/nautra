// SPDX-License-Identifier: Apache-2.0
//! The connections nautra's own kernel opens for its programs (ADR-0013 §5).
//! Each is one stream, read here as HTTP, and as HTTPS behind a certificate
//! made for this run, exactly as a connection of ADR-0010's guest is.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use wasmtime::{Caller, Error, Linker};

use super::gate::Kept;
use super::translated::{block, memory};
use super::ModuleCtx;

const MAX_OPEN: usize = 256;
const WINDOW: usize = 64 << 10;

struct Conn {
    to: WriteHalf<DuplexStream>,
    from: ReadHalf<DuplexStream>,
    kept: Vec<u8>,
    out: Vec<u8>,
    ended: bool,
    broken: bool,
}

impl Conn {
    async fn fill(&mut self) {
        if self.ended || !self.kept.is_empty() {
            return;
        }
        let mut buffer = vec![0; WINDOW];
        if let Ok(read) = tokio::time::timeout(Duration::ZERO, self.from.read(&mut buffer)).await {
            match read {
                Ok(0) | Err(_) => self.ended = true,
                Ok(n) => self.kept.extend_from_slice(&buffer[..n]),
            }
        }
    }

    async fn flush(&mut self) {
        while !self.out.is_empty() {
            match tokio::time::timeout(Duration::ZERO, self.to.write(&self.out)).await {
                Ok(Ok(n)) if n > 0 => {
                    self.out.drain(..n);
                }
                Ok(Ok(_)) | Ok(Err(_)) => {
                    self.out.clear();
                    self.broken = true;
                }
                Err(_) => break,
            }
        }
    }

    fn room(&self) -> usize {
        WINDOW.saturating_sub(self.out.len())
    }

    fn mark(&self) -> (usize, usize, bool, bool) {
        (self.kept.len(), self.out.len(), self.ended, self.broken)
    }

    async fn take(&mut self, most: usize) -> Vec<u8> {
        if self.kept.is_empty() && !self.ended {
            let mut buffer = vec![0; most.min(WINDOW)];
            match self.from.read(&mut buffer).await {
                Ok(0) | Err(_) => self.ended = true,
                Ok(n) => self.kept.extend_from_slice(&buffer[..n]),
            }
        }
        let n = most.min(self.kept.len());
        self.kept.drain(..n).collect()
    }
}

pub(super) struct KernelNet {
    kept: Kept,
    open: HashMap<i64, Conn>,
    next: i64,
}

impl KernelNet {
    pub(super) fn of(kept: Kept) -> KernelNet {
        KernelNet { kept, open: HashMap::new(), next: 1 }
    }
}

fn net<'a>(caller: &'a mut Caller<'_, ModuleCtx>) -> Option<&'a mut KernelNet> {
    caller.data_mut().net.as_mut()
}

pub(super) fn add_to_linker(linker: &mut Linker<ModuleCtx>) -> Result<(), Error> {
    linker.func_wrap("nautra_kernel", "net_open", |mut caller: Caller<'_, ModuleCtx>, name: i32, port: i64| -> Result<i64, Error> {
        let memory = memory(&mut caller)?;
        let name = {
            let data = memory.data(&caller);
            let Some((base, len)) = block(data, name) else { return Ok(-14) };
            String::from_utf8_lossy(&data[base..base + len]).into_owned()
        };
        let Ok(port) = u16::try_from(port) else { return Ok(-22) };
        let Some(net) = net(&mut caller) else { return Ok(-101) };
        if !net.kept.opens(&name, port) {
            return Ok(-111);
        }
        if net.open.len() >= MAX_OPEN {
            return Ok(-24);
        }
        let (near, far) = tokio::io::duplex(WINDOW);
        net.kept.serve(name, port, near);
        let (from, to) = tokio::io::split(far);
        let id = net.next;
        net.next += 1;
        net.open.insert(id, Conn { to, from, kept: Vec::new(), out: Vec::new(), ended: false, broken: false });
        Ok(id)
    })?;
    linker.func_wrap_async("nautra_kernel", "net_send", |mut caller: Caller<'_, ModuleCtx>, (id, m, at, count): (i64, i32, i64, i64)| {
        Box::new(async move {
            let room = {
                let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) else { return Ok(-9i64) };
                conn.flush().await;
                if conn.broken {
                    return Ok(-32);
                }
                if conn.room() == 0 {
                    tokio::task::yield_now().await;
                    let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) else { return Ok(-9i64) };
                    conn.flush().await;
                    conn.room()
                } else {
                    conn.room()
                }
            };
            let (Ok(at), Ok(count)) = (usize::try_from(at), usize::try_from(count)) else { return Ok(-14) };
            if count == 0 {
                return Ok(0);
            }
            if room == 0 {
                return Ok(-11);
            }
            let memory = memory(&mut caller)?;
            let sent = {
                let data = memory.data(&caller);
                let Some((base, len)) = block(data, m) else { return Ok(-14) };
                if at + count > len {
                    return Ok(-14);
                }
                data[base + at..base + at + count.min(room)].to_vec()
            };
            let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) else { return Ok(-9) };
            conn.out.extend_from_slice(&sent);
            conn.flush().await;
            tokio::task::yield_now().await;
            if let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) {
                conn.flush().await;
            }
            Ok(sent.len() as i64)
        })
    })?;
    linker.func_wrap_async("nautra_kernel", "net_recv", |mut caller: Caller<'_, ModuleCtx>, (id, m, at, count, wait): (i64, i32, i64, i64, i64)| {
        Box::new(async move {
            let (Ok(at), Ok(count)) = (usize::try_from(at), usize::try_from(count)) else { return Ok(-14i64) };
            let got = {
                let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) else { return Ok(-9) };
                if wait == 0 {
                    conn.fill().await;
                    if conn.kept.is_empty() && !conn.ended {
                        tokio::task::yield_now().await;
                        let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) else { return Ok(-9) };
                        conn.flush().await;
                        conn.fill().await;
                        if conn.kept.is_empty() && !conn.ended {
                            return Ok(-11);
                        }
                    }
                }
                let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) else { return Ok(-9) };
                conn.take(count).await
            };
            let memory = memory(&mut caller)?;
            let data = memory.data_mut(&mut caller);
            let Some((base, len)) = block(data, m) else { return Ok(-14) };
            if at + got.len() > len {
                return Ok(-14);
            }
            data[base + at..base + at + got.len()].copy_from_slice(&got);
            Ok(got.len() as i64)
        })
    })?;
    linker.func_wrap_async("nautra_kernel", "net_ready", |mut caller: Caller<'_, ModuleCtx>, (id,): (i64,)| {
        Box::new(async move {
            let Some(conn) = net(&mut caller).and_then(|net| net.open.get_mut(&id)) else { return Ok(8i64) };
            conn.fill().await;
            conn.flush().await;
            let readable = if conn.kept.is_empty() && !conn.ended { 0 } else { 1 };
            let writable = if conn.room() > 0 || conn.broken { 4 } else { 0 };
            Ok(readable | writable | if conn.ended { 16 } else { 0 } | if conn.broken { 8 } else { 0 })
        })
    })?;
    linker.func_wrap_async("nautra_kernel", "net_wait", |mut caller: Caller<'_, ModuleCtx>, (ms,): (i64,)| {
        Box::new(async move {
            let begun = Instant::now();
            let before: HashMap<i64, (usize, usize, bool, bool)> = match net(&mut caller) {
                Some(net) => net.open.iter().map(|(id, conn)| (*id, conn.mark())).collect(),
                None => return Ok(0i64),
            };
            loop {
                let Some(net) = net(&mut caller) else { return Ok(0i64) };
                for (id, conn) in net.open.iter_mut() {
                    conn.fill().await;
                    conn.flush().await;
                    if before.get(id) != Some(&conn.mark()) {
                        return Ok(1);
                    }
                }
                if ms >= 0 && begun.elapsed() >= Duration::from_millis(ms as u64) {
                    return Ok(0);
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
    })?;
    linker.func_wrap("nautra_kernel", "net_close", |mut caller: Caller<'_, ModuleCtx>, id: i64| -> i64 {
        match net(&mut caller).and_then(|net| net.open.remove(&id)) {
            Some(mut conn) => {
                if !conn.out.is_empty() && !conn.broken {
                    tokio::spawn(async move {
                        let _ = conn.to.write_all(&conn.out).await;
                        let _ = conn.to.shutdown().await;
                    });
                }
                1
            }
            None => 0,
        }
    })?;
    linker.func_wrap("nautra_kernel", "exit", |_caller: Caller<'_, ModuleCtx>, code: i64| -> Result<i64, Error> {
        Err(Error::new(wasmtime_wasi::I32Exit(code as i32)))
    })?;
    linker.func_wrap("nautra_kernel", "net_trust", |mut caller: Caller<'_, ModuleCtx>, buffer: i32| -> Result<i64, Error> {
        let Some(pem) = net(&mut caller).map(|net| net.kept.pem().as_bytes().to_vec()) else { return Ok(0) };
        let memory = memory(&mut caller)?;
        let data = memory.data_mut(&mut caller);
        if let Some((base, len)) = block(data, buffer) {
            if len >= pem.len() {
                data[base..base + pem.len()].copy_from_slice(&pem);
            }
        }
        Ok(pem.len() as i64)
    })?;
    Ok(())
}
