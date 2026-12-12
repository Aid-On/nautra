// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;

use wasmtime::{Caller, Error, Extern, Func, Linker, Memory, Module, Ref, RefType, Table, TableType, TypedFunc};

use super::ModuleCtx;

type Entry = TypedFunc<(i32, i64, i32, i64, i64), i64>;

#[derive(Default)]
pub(super) struct Translated {
    entries: HashMap<(i64, i64), u64>,
    modules: Vec<Option<Entry>>,
    shared: Option<(Table, Func)>,
    kept: Option<std::path::PathBuf>,
}

impl Translated {
    pub(super) fn kept_in(dir: Option<&std::path::Path>) -> Self {
        Translated { kept: dir.map(|dir| dir.join("translated")), ..Default::default() }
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
            let (table, find) = shared(&mut caller)?;
            let kept = caller.data().translated.kept.clone();
            if let Some(dir) = &kept {
                private_dir(dir);
            }
            let module = super::compiled::code::<Module>(kept.as_deref(), caller.engine(), &wasm)?;
            let mut linker: Linker<ModuleCtx> = Linker::new(caller.engine());
            linker.define(&mut caller, "env", "memory", memory)?;
            linker.define(&mut caller, "env", "code", table)?;
            linker.define(&mut caller, "env", "find", find)?;
            let instance = linker.instantiate_async(&mut caller, &module).await?;
            let count = module.exports().count();
            let mut runs = Vec::with_capacity(count);
            for k in 0..count {
                runs.push(instance.get_typed_func::<(i32, i64, i32, i64, i64), i64>(&mut caller, &k.to_string())?);
            }
            let first = caller.data().translated.modules.len() as u64;
            for run in &runs {
                table.grow(&mut caller, 1, Ref::Func(Some(*run.func())))?;
            }
            if table.size(&caller) != first + count as u64 {
                return Err(Error::msg("the table of translated code is out of step"));
            }
            let state = &mut caller.data_mut().translated;
            state.modules.extend(runs.into_iter().map(Some));
            for (pc, k) in starts {
                if (0..count as i64).contains(&k) {
                    state.entries.insert((space, pc), first + k as u64);
                }
            }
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
    linker.func_wrap("nautra_kernel", "drop", |mut caller: Caller<'_, ModuleCtx>, id: i64| -> i64 {
        let table = caller.data().translated.shared.map(|(table, _)| table);
        let found = usize::try_from(id).ok().filter(|&id| id < caller.data().translated.modules.len());
        let Some(slot) = found else { return -1 };
        if let Some(table) = table {
            let _ = table.set(&mut caller, slot as u64, Ref::Func(None));
        }
        let state = &mut caller.data_mut().translated;
        state.modules[slot] = None;
        state.entries.retain(|_, held| *held != slot as u64);
        0
    })?;
    Ok(())
}
