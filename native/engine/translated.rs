// SPDX-License-Identifier: Apache-2.0

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, TryRecvError};

use wasmtime::{Caller, Error, Extern, Func, Linker, Memory, Module, Ref, RefType, Table, TableType, TypedFunc};

use super::ModuleCtx;

type Entry = TypedFunc<(i32, i64, i32, i64, i64), i64>;

struct Waiting {
    space: i64,
    first: u64,
    count: u64,
    starts: Vec<(i64, i64)>,
    made: Receiver<Result<Module, String>>,
}

#[derive(Default)]
pub(super) struct Translated {
    entries: HashMap<(i64, i64), u64>,
    modules: Vec<Option<Entry>>,
    shared: Option<(Table, Func)>,
    kept: Option<std::path::PathBuf>,
    waiting: Vec<Waiting>,
    dropped: HashSet<u64>,
}

impl Translated {
    pub(super) fn kept_in(dir: Option<&std::path::Path>) -> Self {
        let mut made = Translated::default();
        made.kept = dir.map(|dir| dir.join("translated"));
        made
    }
}

static SPENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Drop for Translated {
    fn drop(&mut self) {
        if std::env::var_os("NAUTRA_TRANSLATED_TIMING").is_some() && !self.modules.is_empty() {
            eprintln!("translated: {} loads, {} ms making or reading code", LOADS.load(std::sync::atomic::Ordering::Relaxed), SPENT.load(std::sync::atomic::Ordering::Relaxed) / 1000);
        }
    }
}

const PAYLOAD: usize = 12;
const AT_PC: usize = 256;
const AT_STOP: usize = 280;

#[cfg(unix)]
fn private_dir(dir: &std::path::Path) {
    use std::os::unix::fs::DirBuilderExt;
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
}

#[cfg(not(unix))]
fn private_dir(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
}

fn memory(caller: &mut Caller<'_, ModuleCtx>) -> Result<Memory, Error> {
    match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => Ok(memory),
        _ => Err(Error::msg("the kernel exports no memory")),
    }
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn long(data: &[u8], at: usize) -> Option<i64> {
    data.get(at..at + 8).map(|b| i64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

fn block(data: &[u8], handle: i32) -> Option<(usize, usize)> {
    let at = usize::try_from(handle).ok()?;
    let len = word(data, at + 4)? as usize;
    let base = at + PAYLOAD;
    data.get(base..base + len)?;
    Some((base, len))
}

fn shared(caller: &mut Caller<'_, ModuleCtx>) -> Result<(Table, Func), Error> {
    if let Some(both) = caller.data().translated.shared {
        return Ok(both);
    }
    let table = Table::new(&mut *caller, TableType::new(RefType::FUNCREF, 0, None), Ref::Func(None))?;
    let find = Func::wrap(&mut *caller, |caller: Caller<'_, ModuleCtx>, space: i64, pc: i64| -> i32 {
        match caller.data().translated.entries.get(&(space, pc)) {
            Some(&slot) => slot as i32,
            None => -1,
        }
    });
    caller.data_mut().translated.shared = Some((table, find));
    Ok((table, find))
}

async fn settle(caller: &mut Caller<'_, ModuleCtx>, memory: Memory) -> Result<(), Error> {
    if caller.data().translated.waiting.is_empty() {
        return Ok(());
    }
    let mut ready = Vec::new();
    let mut still = Vec::new();
    for waiting in std::mem::take(&mut caller.data_mut().translated.waiting) {
        match waiting.made.try_recv() {
            Ok(made) => ready.push((waiting, made)),
            Err(TryRecvError::Empty) => still.push(waiting),
            Err(TryRecvError::Disconnected) => {}
        }
    }
    caller.data_mut().translated.waiting = still;
    let (table, find) = shared(caller)?;
    for (waiting, made) in ready {
        let Ok(module) = made else { continue };
        let mut linker: Linker<ModuleCtx> = Linker::new(caller.engine());
        linker.define(&mut *caller, "env", "memory", memory)?;
        linker.define(&mut *caller, "env", "code", table)?;
        linker.define(&mut *caller, "env", "find", find)?;
        let instance = linker.instantiate_async(&mut *caller, &module).await?;
        let count = module.exports().count() as u64;
        for k in 0..count {
            let slot = waiting.first + k;
            if caller.data().translated.dropped.contains(&slot) {
                continue;
            }
            let run = instance.get_typed_func::<(i32, i64, i32, i64, i64), i64>(&mut *caller, &k.to_string())?;
            table.set(&mut *caller, slot, Ref::Func(Some(*run.func())))?;
            caller.data_mut().translated.modules[slot as usize] = Some(run);
        }
        let state = &mut caller.data_mut().translated;
        for (pc, k) in waiting.starts {
            let slot = waiting.first + k as u64;
            if (0..count as i64).contains(&k) && !state.dropped.contains(&slot) {
                state.entries.insert((waiting.space, pc), slot);
            }
        }
    }
    Ok(())
}

pub(super) fn add_to_linker(linker: &mut Linker<ModuleCtx>) -> Result<(), Error> {
    linker.func_wrap_async("nautra_kernel", "load", |mut caller: Caller<'_, ModuleCtx>, (space, code, heads): (i64, i32, i32)| {
        Box::new(async move {
            let memory = memory(&mut caller)?;
            let (wasm, starts) = {
                let data = memory.data(&caller);
                let Some((base, len)) = block(data, code) else { return Ok(-1i64) };
                let Some((hbase, hlen)) = block(data, heads) else { return Ok(-1i64) };
                let wasm = data[base..base + len].to_vec();
                let starts: Vec<(i64, i64)> = (0..hlen / 16).filter_map(|k| Some((long(data, hbase + k * 16)?, long(data, hbase + k * 16 + 8)?))).collect();
                (wasm, starts)
            };
            let count = starts.iter().map(|&(_, k)| k + 1).max().unwrap_or(0).max(0) as u64;
            let (table, _) = shared(&mut caller)?;
            let first = table.grow(&mut caller, count, Ref::Func(None))?;
            let state = &mut caller.data_mut().translated;
            if state.modules.len() as u64 != first {
                return Err(Error::msg("the table of translated code is out of step"));
            }
            state.modules.extend((0..count).map(|_| None));
            let kept = state.kept.clone();
            let engine = caller.engine().clone();
            let (sent, made) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                if let Some(dir) = &kept {
                    private_dir(dir);
                }
                let began = std::time::Instant::now();
                let made = super::compiled::code::<super::compiled::Small>(kept.as_deref(), &engine, &wasm).map(|small| small.0).map_err(|error| error.to_string());
                SPENT.fetch_add(began.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
                LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let _ = sent.send(made);
            });
            caller.data_mut().translated.waiting.push(Waiting { space, first, count, starts, made });
            settle(&mut caller, memory).await?;
            Ok(first as i64)
        })
    })?;
    linker.func_wrap_async("nautra_kernel", "enter", |mut caller: Caller<'_, ModuleCtx>, (space, mem, regs, budget): (i64, i32, i32, i64)| {
        Box::new(async move {
            let memory = memory(&mut caller)?;
            let (mbase, msize, rbase) = {
                let data = memory.data(&caller);
                let (Some((mbase, msize)), Some((rbase, rlen))) = (block(data, mem), block(data, regs)) else { return Ok(0i64) };
                if rlen < 1024 || mbase > i32::MAX as usize || rbase > i32::MAX as usize {
                    return Ok(0);
                }
                (mbase as i32, msize as i64, rbase)
            };
            settle(&mut caller, memory).await?;
            let mut done = 0i64;
            while done < budget {
                let (pc, stop) = {
                    let data = memory.data(&caller);
                    (long(data, rbase + AT_PC).unwrap_or(0), long(data, rbase + AT_STOP).unwrap_or(1))
                };
                if stop != 0 {
                    break;
                }
                let state = &caller.data().translated;
                let Some(run) = state.entries.get(&(space, pc)).and_then(|&slot| state.modules[slot as usize].clone()) else { break };
                let total = run.call_async(&mut caller, (mbase, msize, rbase as i32, budget, done)).await?;
                if total <= done {
                    break;
                }
                done = total;
            }
            Ok(done)
        })
    })?;
    linker.func_wrap_async("nautra_kernel", "ready", |mut caller: Caller<'_, ModuleCtx>, (id,): (i64,)| {
        Box::new(async move {
            let memory = memory(&mut caller)?;
            settle(&mut caller, memory).await?;
            let state = &caller.data().translated;
            let Some(slot) = usize::try_from(id).ok().filter(|&slot| slot < state.modules.len()) else { return Ok(-1i64) };
            if state.modules[slot].is_some() || state.dropped.contains(&(slot as u64)) {
                return Ok(1);
            }
            let waits = state.waiting.iter().any(|w| w.first <= slot as u64 && (slot as u64) < w.first + w.count);
            Ok(if waits { 0 } else { -1 })
        })
    })?;
    linker.func_wrap("nautra_kernel", "drop", |mut caller: Caller<'_, ModuleCtx>, id: i64| -> i64 {
        let table = caller.data().translated.shared.map(|(table, _)| table);
        let found = usize::try_from(id).ok().filter(|&id| id < caller.data().translated.modules.len());
        let Some(slot) = found else { return -1 };
        if let Some(table) = table {
            let _ = table.set(&mut caller, slot as u64, Ref::Func(None));
        }
        let state = &mut caller.data_mut().translated;
        state.modules[slot] = None;
        state.dropped.insert(slot as u64);
        state.entries.retain(|_, held| *held != slot as u64);
        0
    })?;
    Ok(())
}
