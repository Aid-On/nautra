// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;

use wasmtime::{Caller, Error, Extern, Linker, Memory, Module, TypedFunc};

use super::ModuleCtx;

type Entry = TypedFunc<(i32, i64, i32, i64), i64>;

#[derive(Default)]
pub(super) struct Translated {
    entries: HashMap<(i64, i64), usize>,
    modules: Vec<Option<Entry>>,
}

const PAYLOAD: usize = 12;
const AT_PC: usize = 256;
const AT_STOP: usize = 280;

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

pub(super) fn add_to_linker(linker: &mut Linker<ModuleCtx>) -> Result<(), Error> {
    linker.func_wrap_async("nautra_kernel", "load", |mut caller: Caller<'_, ModuleCtx>, (space, code, heads): (i64, i32, i32)| {
        Box::new(async move {
            let memory = memory(&mut caller)?;
            let (wasm, starts) = {
                let data = memory.data(&caller);
                let Some((base, len)) = block(data, code) else { return Ok(-1i64) };
                let Some((hbase, hlen)) = block(data, heads) else { return Ok(-1i64) };
                let wasm = data[base..base + len].to_vec();
                let starts: Vec<i64> = (0..hlen / 8).filter_map(|k| long(data, hbase + k * 8)).collect();
                (wasm, starts)
            };
            let module = Module::new(caller.engine(), &wasm)?;
            let mut linker: Linker<ModuleCtx> = Linker::new(caller.engine());
            linker.define(&mut caller, "env", "memory", memory)?;
            let instance = linker.instantiate_async(&mut caller, &module).await?;
            let run: Entry = instance.get_typed_func(&mut caller, "run")?;
            let state = &mut caller.data_mut().translated;
            let id = state.modules.len();
            state.modules.push(Some(run));
            for pc in starts {
                state.entries.insert((space, pc), id);
            }
            Ok(id as i64)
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
                let Some(run) = state.entries.get(&(space, pc)).and_then(|&id| state.modules[id].clone()) else { break };
                let ran = run.call_async(&mut caller, (mbase, msize, rbase as i32, budget - done)).await?;
                done += ran;
                if ran == 0 {
                    break;
                }
            }
            Ok(done)
        })
    })?;
    linker.func_wrap("nautra_kernel", "drop", |mut caller: Caller<'_, ModuleCtx>, id: i64| -> i64 {
        let state = &mut caller.data_mut().translated;
        match usize::try_from(id).ok().and_then(|id| state.modules.get_mut(id)) {
            Some(slot) => {
                *slot = None;
                let gone = id as usize;
                state.entries.retain(|_, held| *held != gone);
                0
            }
            None => -1,
        }
    })?;
    Ok(())
}
