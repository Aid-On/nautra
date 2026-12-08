// SPDX-License-Identifier: Apache-2.0
//! `[invoke]` with a core module: the same run for every request, so what does
//! not change from one request to the next is done once, when the service
//! starts. The guest is read, compiled and linked against WASI preview 1 then;
//! a request makes only its own store and instance from that, with its own
//! view of the host built from the request as in any run, and nothing of one
//! request is seen by the next.
//!
//! The instances come from wasmtime's pooling allocator: their memories,
//! tables and stacks are slots reserved once and reset after each run, rather
//! than mapped and unmapped for every request. A request runs on the
//! service's own threads rather than one started for it.
//!
//! Whatever this cannot take is run the way every other run is
//! (`run_captured`): a component, a run with tools, checks or a record, a
//! guest the pool cannot hold, a file that changed since the service started,
//! or a request that arrives when every slot is in use.

use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, LazyLock, Mutex};
use std::collections::HashMap;

use serde_json::Value;
use wasmtime::{Engine, InstanceAllocationStrategy, InstancePre, Module, PoolConcurrencyLimitError, PoolingAllocationConfig, Store};
use wasmtime_wasi::p2::pipe::MemoryOutputPipe;
use wasmparser::{Parser, Payload};

use super::outbound::Audit;
use super::{
    captured, exit_report, inspect, module_linker, native, prepare, refused, store_limits, tick, tools, wasi_builder, Capture, Captured, Deadline,
    Limits, ModuleCtx,
};

/// A core module ready to be instantiated once per request.
pub(super) struct Prepared {
    pre: InstancePre<ModuleCtx>,
    limits: Limits,
    path: String,
    stamp: Stamp,
}

/// What says the file on disk is still the one that was compiled. A run
/// reads its guest anew each time, so a request after the file changed runs
/// the new one.
#[derive(PartialEq)]
struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Stamp {
    fn of(path: &str) -> Option<Stamp> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Stamp {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }
}

/// Prepares the run `request` describes, or `None` when it is one this path
/// does not take.
pub(super) fn prepare_module(request: &Value) -> Option<Prepared> {
    let named = |field: &str| request[field].as_array().is_some_and(|items| !items.is_empty());
    if native::is_native(request) || named("tools") || named("checks") || request["journal"]["path"].as_str().is_some_and(|path| !path.is_empty()) {
        return None;
    }
    let path = request["path"].as_str()?.to_owned();
    let stamp = Stamp::of(&path)?;
    let bytes = std::fs::read(&path).ok()?;
    if inspect::is_component(&bytes) || !fits_the_pool(&bytes) {
        return None;
    }
    let limits = Limits::of(request);
    let engine = pooled_engine(&limits)?;
    // A module the pool cannot hold (more memories or a larger table than
    // a slot has) is refused here, and runs the ordinary way.
    let module = Module::from_binary(&engine, &bytes).ok()?;
    let pre = module_linker(&engine).ok()?.instantiate_pre(&module).ok()?;
    // Read once more: a file written while it was being compiled is not
    // taken for the one that was.
    (Stamp::of(&path)? == stamp).then_some(Prepared { pre, limits, path, stamp })
}

/// A slot's memory is at most 4 GiB, all a 32-bit memory can be. A guest
/// with a 64-bit memory is not held to that, and runs the ordinary way.
fn fits_the_pool(bytes: &[u8]) -> bool {
    for payload in Parser::new(0).parse_all(bytes) {
        match payload {
            Ok(Payload::MemorySection(reader)) => {
                for memory in reader {
                    match memory {
                        Ok(memory) if !memory.memory64 && !memory.shared => {}
                        _ => return false,
                    }
                }
            }
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    true
}

/// One pooled engine per setting of the two ceilings that change what is
/// compiled, as `shared_engine` keeps; `None` where the pool's address space
/// cannot be reserved (a low `ulimit -v`, for one). The pool is wasmtime's
/// default: up to 1000 instances at once, each memory in a 4 GiB slot of
/// address space that is reserved, not used.
fn pooled_engine(limits: &Limits) -> Option<Engine> {
    static ENGINES: LazyLock<Mutex<HashMap<(bool, bool), Option<Engine>>>> = LazyLock::new(Default::default);
    let key = (limits.fuel > 0, limits.timeout_ms > 0);
    let mut engines = ENGINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    engines
        .entry(key)
        .or_insert_with(|| {
            let mut config = super::engine_config(limits);
            config.allocation_strategy(InstanceAllocationStrategy::Pooling(PoolingAllocationConfig::default()));
            let engine = Engine::new(&config).ok()?;
            if key.1 {
                tick(&engine);
            }
            Some(engine)
        })
        .clone()
}

/// One request: a fresh instance of the prepared module given `stdin`, or
/// the ordinary run when this one cannot be taken here. A run with a deadline
/// yields its thread at each tick of the epoch, so it runs on the service's
/// own threads beside the others; one with no deadline may compute for as
/// long as it likes, and is given a thread of the blocking pool so that it
/// holds up no other request.
pub(super) async fn invoke(prepared: Arc<Prepared>, request: Arc<Value>, stdin: Vec<u8>) -> Captured {
    let ran = if prepared.limits.timeout_ms > 0 {
        run(&prepared, &request, stdin).await
    } else {
        let runtime = tokio::runtime::Handle::current();
        let (prepared, request) = (prepared.clone(), request.clone());
        match tokio::task::spawn_blocking(move || runtime.block_on(run(&prepared, &request, stdin))).await {
            Ok(ran) => ran,
            Err(_) => Ran::Captured(Captured { exit_code: 125, error: "the run was lost".into(), stdout: String::new(), stderr: String::new() }),
        }
    };
    match ran {
        Ran::Captured(outcome) => outcome,
        Ran::Elsewhere(stdin) => tools::run_tool((*request).clone(), stdin).await,
    }
}

enum Ran {
    Captured(Captured),
    /// Not run: the ordinary way is to run it, with the input given back.
    Elsewhere(Vec<u8>),
}

/// The same steps as `run_with` for a core module, in the same order and
/// with the same reports, from the prepared module.
async fn run(prepared: &Prepared, request: &Value, stdin: Vec<u8>) -> Ran {
    if Stamp::of(&prepared.path).as_ref() != Some(&prepared.stamp) {
        return Ran::Elsewhere(stdin);
    }
    let capture = Capture { stdin, out: MemoryOutputPipe::new(tools::MAX_BYTES), err: MemoryOutputPipe::new(tools::MAX_BYTES) };
    let report = match report(prepared, request, &capture).await {
        Some(report) => report,
        None => return Ran::Elsewhere(capture.stdin),
    };
    Ran::Captured(captured(&report, &capture))
}

/// `None` when every slot of the pool is in use: nothing of the guest has run.
async fn report(prepared: &Prepared, request: &Value, capture: &Capture) -> Option<Value> {
    let limits = &prepared.limits;
    let prepared_view = Audit::of(request).and_then(|audit| wasi_builder(request, audit, Some(capture)));
    let mut wasi = match prepared_view {
        Ok(wasi) => wasi,
        Err(reason) => return Some(refused(reason)),
    };
    let deadline = Deadline::arm(limits.timeout_ms);
    let mut store = Store::new(prepared.pre.module().engine(), ModuleCtx { wasi: wasi.build_p1(), limits: store_limits(limits) });
    store.limiter(|ctx| &mut ctx.limits);
    prepare(&mut store, limits, &deadline, true);
    let instance = match prepared.pre.instantiate_async(&mut store).await {
        Ok(instance) => instance,
        Err(error) if error.downcast_ref::<PoolConcurrencyLimitError>().is_some() => return None,
        Err(error) => return Some(refused(format!("cannot instantiate: {error}"))),
    };
    let Ok(start) = instance.get_typed_func::<(), ()>(&mut store, "_start") else {
        return Some(refused("the module exports no `_start`; nautra runs WASI commands".into()));
    };
    let ended = deadline.hold(start.call_async(&mut store, ())).await;
    Some(exit_report(ended, limits))
}
