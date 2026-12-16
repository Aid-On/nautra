// SPDX-License-Identifier: Apache-2.0

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ring::digest::{digest, Context, SHA256};
use serde_json::{json, Value};
use wasmtime::{Caller, Error, Extern, Func, Linker, Store, Val};

use super::translated::{block, memory};
use super::ModuleCtx;

const CLOCK: u8 = 1;
const RANDOM: u8 = 2;
const SLICE: u8 = 3;
const ANSWER: u8 = 4;
const END: u8 = 5;
const WITNESS: u8 = 0;
const ASKED: [(&str, Option<(usize, Option<usize>)>); 14] = [
    ("net_open", None),
    ("net_listen", None),
    ("net_accept", None),
    ("net_peer", None),
    ("net_shut", None),
    ("net_send", None),
    ("net_recv", Some((1, Some(2)))),
    ("net_ready", None),
    ("net_wait", None),
    ("net_close", None),
    ("net_trust", Some((0, None))),
    ("input", Some((0, Some(1)))),
    ("input_ready", None),
    ("signalled", None),
];
const MAGIC: &[u8] = b"nautra-linux-record-1\n";
const SEAL: usize = 32;
const ROOM: usize = 1 << 16;
const CLOCKS: usize = 4;

#[derive(Default)]
pub(super) enum Tape {
    #[default]
    Off,
    Writing(Writer),
    Reading(Reader),
}

pub(super) struct Writer {
    file: File,
    held: Vec<u8>,
    last: [i64; CLOCKS],
    failed: Option<String>,
    seal: Context,
    heard: Heard,
}

#[derive(Debug, PartialEq)]
enum Told {
    Clock(usize, i64),
    Random(Vec<u8>),
    Answer(u8, i64, Vec<u8>),
}

pub(super) struct Reader {
    told: VecDeque<Told>,
    slices: VecDeque<(i64, i64)>,
    end: Ending,
    secrets: Vec<(String, String)>,
    heard: Heard,
}

struct Ending {
    exit: i64,
    out: [u8; 32],
    err: [u8; 32],
    did: [u8; 32],
}

struct Heard {
    out: Context,
    err: Context,
    did: Context,
}

impl Heard {
    fn new() -> Self {
        Heard { out: Context::new(&SHA256), err: Context::new(&SHA256), did: Context::new(&SHA256) }
    }

    fn at(self, exit: i64) -> Ending {
        Ending { exit, out: sum(self.out), err: sum(self.err), did: sum(self.did) }
    }
}

#[derive(Debug)]
pub(super) struct Left(String);

impl std::fmt::Display for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the run left its record: {}", self.0)
    }
}

impl std::error::Error for Left {}

fn left(how: String) -> Error {
    Error::new(Left(how))
}

fn sum(context: Context) -> [u8; 32] {
    context.finish().as_ref().try_into().unwrap_or([0; 32])
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unrecordable(request: &Value, captured: bool) -> Option<&'static str> {
    let some = |value: &Value| value.as_array().is_some_and(|all| !all.is_empty());
    if captured {
        Some("a run that is a tool or a check")
    } else if some(&request["tools"]) {
        Some("a run that has tools or checks")
    } else if request["mounts"].as_array().into_iter().flatten().any(|mount| mount["guest"] == json!("/nautra-kept")) {
        Some("a run with --warm")
    } else if some(&request["net"]["published"]) || request["listen"].as_str().is_some_and(|text| !text.is_empty()) {
        Some("a run with a published port (-p)")
    } else {
        None
    }
}

fn held_names(secrets: &Value) -> Vec<(String, String)> {
    secrets.as_array().into_iter().flatten().filter_map(|pair| Some((pair[0].as_str()?.to_owned(), pair[1].as_str()?.to_owned()))).collect()
}

fn secrets_of(request: &Value) -> Value {
    request["secrets"].as_array().into_iter().flatten().map(|secret| json!([secret["name"], secret["placeholder"]])).collect()
}

fn header(request: &Value, kernel: &[u8]) -> Value {
    let secrets = secrets_of(request);
    let mut start = json!([request["args"], request["memory_bytes"], request["stdin"]]).to_string();
    for (name, placeholder) in held_names(&secrets) {
        start = start.replace(&placeholder, &format!("the secret {name}"));
    }
    json!({
        "kernel": hex(digest(&SHA256, kernel).as_ref()),
        "processor": std::env::consts::ARCH,
        "start": hex(digest(&SHA256, start.as_bytes()).as_ref()),
        "secrets": secrets,
    })
}

impl Tape {
    pub(super) fn of(request: &Value, kernel: &[u8], captured: bool) -> Result<Self, String> {
        let named = |name: &str| std::env::var(name).ok().filter(|path| !path.is_empty());
        let (record, replay) = (named("NAUTRA_KERNEL_RECORD"), named("NAUTRA_KERNEL_REPLAY"));
        if record.is_none() && replay.is_none() {
            return Ok(Tape::Off);
        }
        if record.is_some() && replay.is_some() {
            return Err("NAUTRA_KERNEL_RECORD and NAUTRA_KERNEL_REPLAY cannot both be set".into());
        }
        if let Some(what) = unrecordable(request, captured) {
            return Err(format!("{what} cannot be recorded or replayed yet"));
        }
        let header = header(request, kernel);
        if let Some(path) = replay {
            let bytes = std::fs::read(&path).map_err(|error| format!("cannot read the record {path}: {error}"))?;
            return Reader::of(&bytes, &header).map(Tape::Reading).map_err(|reason| format!("the record {path}: {reason}"));
        }
        let path = record.unwrap_or_default();
        let file = super::files::append(&path, true).map_err(|error| format!("cannot start the record {path}: {error}"))?;
        let mut held = MAGIC.to_vec();
        held.extend_from_slice(format!("{header}\n").as_bytes());
        Ok(Tape::Writing(Writer { file, held, last: [0; CLOCKS], failed: None, seal: Context::new(&SHA256), heard: Heard::new() }))
    }

    fn on(&self) -> bool {
        !matches!(self, Tape::Off)
    }

    pub(super) fn replays(&self) -> bool {
        matches!(self, Tape::Reading(_))
    }

    pub(super) fn as_it_was(&self, request: &Value) -> Value {
        let mut request = request.clone();
        let Tape::Reading(reader) = self else { return request };
        for (name, now) in held_names(&secrets_of(&request)) {
            let Some((_, then)) = reader.secrets.iter().find(|(recorded, _)| *recorded == name) else { continue };
            for word in request["args"].as_array_mut().into_iter().flatten() {
                if let Some(text) = word.as_str() {
                    *word = json!(text.replace(&now, then));
                }
            }
        }
        request
    }

    pub(super) fn finished(self, exit: Option<i64>) -> Result<(), Error> {
        match self {
            Tape::Off => Ok(()),
            Tape::Writing(writer) => {
                writer.finished(exit);
                Ok(())
            }
            Tape::Reading(reader) => exit.map_or(Ok(()), |exit| reader.finished(exit)),
        }
    }
}

fn put(out: &mut Vec<u8>, value: i64) {
    let mut left = ((value << 1) ^ (value >> 63)) as u64;
    while left >= 128 {
        out.push(left as u8 | 128);
        left >>= 7;
    }
    out.push(left as u8);
}

fn take(bytes: &mut &[u8]) -> Option<i64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 127) << shift;
        if byte < 128 {
            return Some((value >> 1) as i64 ^ -((value & 1) as i64));
        }
    }
    None
}

impl Writer {
    fn clock(&mut self, id: usize, now: i64) {
        self.held.push(CLOCK);
        self.held.push(id as u8);
        put(&mut self.held, now.wrapping_sub(self.last[id]));
        self.last[id] = now;
        self.roomed();
    }

    fn random(&mut self, bytes: &[u8]) {
        self.held.push(RANDOM);
        put(&mut self.held, bytes.len() as i64);
        self.held.extend_from_slice(bytes);
        self.roomed();
    }

    fn answer(&mut self, what: u8, result: i64, bytes: &[u8]) {
        self.held.push(ANSWER);
        self.held.push(what);
        put(&mut self.held, result);
        put(&mut self.held, bytes.len() as i64);
        self.held.extend_from_slice(bytes);
        self.roomed();
    }

    fn slice(&mut self, bursts: i64, ran: i64) {
        self.held.push(SLICE);
        put(&mut self.held, bursts);
        put(&mut self.held, ran);
        self.roomed();
    }

    fn roomed(&mut self) {
        if self.held.len() >= ROOM {
            self.flushed();
        }
    }

    fn fail(&mut self, reason: String) {
        self.failed.get_or_insert(reason);
    }

    fn flushed(&mut self) {
        self.seal.update(&self.held);
        self.written();
    }

    fn written(&mut self) {
        if self.failed.is_none() {
            if let Err(error) = self.file.write_all(&self.held) {
                self.failed = Some(error.to_string());
            }
        }
        self.held.clear();
    }

    fn finished(mut self, exit: Option<i64>) {
        if let (Some(exit), None) = (exit, &self.failed) {
            let end = std::mem::replace(&mut self.heard, Heard::new()).at(exit);
            self.held.push(END);
            put(&mut self.held, end.exit);
            self.held.extend_from_slice(&end.out);
            self.held.extend_from_slice(&end.err);
            self.held.extend_from_slice(&end.did);
            self.flushed();
            self.held = sum(self.seal.clone()).to_vec();
            self.written();
        } else {
            self.flushed();
            self.fail("the run was stopped before its end".into());
        }
        if let Some(reason) = &self.failed {
            eprintln!("nautra: the record is not whole and cannot be replayed: {reason}");
        }
    }
}

impl Reader {
    fn of(bytes: &[u8], now: &Value) -> Result<Self, String> {
        if !bytes.starts_with(MAGIC) {
            return Err("this is not a record of a Linux run".into());
        }
        let cut = || "it is not whole: the run did not end, or the file was changed".to_string();
        let (body, seal) = bytes.len().checked_sub(SEAL).and_then(|at| bytes.split_at_checked(at)).ok_or_else(cut)?;
        if digest(&SHA256, body).as_ref() != seal {
            return Err(cut());
        }
        let mut rest = body.strip_prefix(MAGIC).ok_or_else(cut)?;
        let line = rest.iter().position(|&byte| byte == b'\n').ok_or_else(cut)?;
        let then: Value = serde_json::from_slice(&rest[..line]).map_err(|_| cut())?;
        rest = &rest[line + 1..];
        for (name, what) in [("kernel", "nautra's kernel"), ("processor", "kind of processor"), ("start", "image, command or settings")] {
            if then[name] != now[name] {
                return Err(format!("it was made with another {what}"));
            }
        }
        let mut last = [0i64; CLOCKS];
        let (mut told, mut slices) = (VecDeque::new(), VecDeque::new());
        loop {
            let (&kind, after) = rest.split_first().ok_or_else(cut)?;
            rest = after;
            match kind {
                CLOCK => {
                    let (&id, after) = rest.split_first().ok_or_else(cut)?;
                    rest = after;
                    let id = usize::from(id);
                    let moved = take(&mut rest).ok_or_else(cut)?;
                    let at = last.get_mut(id).ok_or_else(cut)?;
                    *at = at.wrapping_add(moved);
                    told.push_back(Told::Clock(id, *at));
                }
                RANDOM => {
                    let len = take(&mut rest).and_then(|len| usize::try_from(len).ok()).ok_or_else(cut)?;
                    told.push_back(Told::Random(rest.get(..len).ok_or_else(cut)?.to_vec()));
                    rest = &rest[len..];
                }
                SLICE => {
                    let bursts = take(&mut rest).ok_or_else(cut)?;
                    let ran = take(&mut rest).ok_or_else(cut)?;
                    slices.push_back((bursts, ran));
                }
                ANSWER => {
                    let (&what, after) = rest.split_first().ok_or_else(cut)?;
                    rest = after;
                    let result = take(&mut rest).ok_or_else(cut)?;
                    let len = take(&mut rest).and_then(|len| usize::try_from(len).ok()).ok_or_else(cut)?;
                    told.push_back(Told::Answer(what, result, rest.get(..len).ok_or_else(cut)?.to_vec()));
                    rest = &rest[len..];
                }
                END => {
                    let exit = take(&mut rest).ok_or_else(cut)?;
                    let sums: [u8; 96] = rest.try_into().map_err(|_| cut())?;
                    let (mut out, mut err, mut did) = ([0; 32], [0; 32], [0; 32]);
                    out.copy_from_slice(&sums[..32]);
                    err.copy_from_slice(&sums[32..64]);
                    did.copy_from_slice(&sums[64..]);
                    return Ok(Reader { told, slices, end: Ending { exit, out, err, did }, secrets: held_names(&then["secrets"]), heard: Heard::new() });
                }
                _ => return Err(cut()),
            }
        }
    }

    fn finished(mut self, exit: i64) -> Result<(), Error> {
        let end = std::mem::replace(&mut self.heard, Heard::new()).at(exit);
        if end.exit != self.end.exit {
            return Err(left(format!("it ended with exit code {exit}, and the record has {}", self.end.exit)));
        }
        if end.out != self.end.out {
            return Err(left("its standard output is not what was recorded".into()));
        }
        if end.err != self.end.err {
            return Err(left("its standard error is not what was recorded".into()));
        }
        if end.did != self.end.did {
            return Err(left("what it sent or wrote to a shared directory is not what was recorded".into()));
        }
        if !self.told.is_empty() || !self.slices.is_empty() {
            return Err(left(format!("it ended with {} answer(s) and {} slice(s) of the record unused", self.told.len(), self.slices.len())));
        }
        Ok(())
    }

    fn clock(&mut self, id: usize) -> Result<i64, Error> {
        match self.told.pop_front() {
            Some(Told::Clock(recorded, now)) if recorded == id => Ok(now),
            next => Err(left(format!("it reads clock {id}, and the record has {}", named(next)))),
        }
    }

    fn random(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        match self.told.pop_front() {
            Some(Told::Random(bytes)) if bytes.len() == len => Ok(bytes),
            next => Err(left(format!("it asks for {len} random bytes, and the record has {}", named(next)))),
        }
    }

    fn answer(&mut self, what: u8) -> Result<(i64, Vec<u8>), Error> {
        match self.told.pop_front() {
            Some(Told::Answer(recorded, result, bytes)) if recorded == what => Ok((result, bytes)),
            next => Err(left(format!("it asks for {}, and the record has {}", asked(what), named(next)))),
        }
    }

    fn slice(&mut self, bursts: i64, ran: i64) -> Result<(), Error> {
        match self.slices.pop_front() {
            Some(recorded) if recorded == (bursts, ran) => Ok(()),
            recorded => Err(left(format!("a slice ends at {:?}, and the record has {recorded:?}", (bursts, ran)))),
        }
    }

    fn next_slice(&self) -> i64 {
        self.slices.front().map_or(i64::MAX, |&(bursts, ran)| bursts << 24 | ran)
    }
}

fn asked(what: u8) -> String {
    match ASKED.get(usize::from(what).wrapping_sub(1)) {
        Some((name, _)) => format!("an answer of {name}"),
        None => "what a shared directory held".into(),
    }
}

fn named(told: Option<Told>) -> String {
    match told {
        None => "nothing more".into(),
        Some(Told::Clock(id, _)) => format!("clock {id}"),
        Some(Told::Random(bytes)) => format!("{} random bytes", bytes.len()),
        Some(Told::Answer(what, ..)) => asked(what),
    }
}

fn now(id: usize) -> Option<i64> {
    static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
    let since = match id {
        0 => SystemTime::now().duration_since(UNIX_EPOCH).ok()?,
        1 => BEGAN.elapsed(),
        _ => return None,
    };
    i64::try_from(since.as_nanos()).ok()
}

const SUCCESS: i32 = 0;
const BAD_ADDRESS: i32 = 21;
const INVALID: i32 = 28;

fn give(caller: &mut Caller<'_, ModuleCtx>, to: i32, bytes: &[u8]) -> Result<i32, Error> {
    let memory = memory(caller)?;
    Ok(if memory.write(caller, to as u32 as usize, bytes).is_ok() { SUCCESS } else { BAD_ADDRESS })
}

fn held(caller: &mut Caller<'_, ModuleCtx>, buffer: i32) -> Result<Vec<u8>, Error> {
    let memory = memory(caller)?;
    let data = memory.data(&*caller);
    Ok(block(data, buffer).map(|(base, len)| data[base..base + len].to_vec()).unwrap_or_default())
}

fn part(caller: &mut Caller<'_, ModuleCtx>, buffer: i32, at: i64, count: i64) -> Result<Vec<u8>, Error> {
    let memory = memory(caller)?;
    let data = memory.data(&*caller);
    let wanted = block(data, buffer).and_then(|(base, len)| {
        let at = usize::try_from(at).ok()?;
        let end = at.checked_add(usize::try_from(count).ok()?)?;
        (end <= len).then(|| data[base + at..base + end].to_vec())
    });
    Ok(wanted.unwrap_or_default())
}

fn heard_by(tape: &mut Tape) -> Option<&mut Heard> {
    match tape {
        Tape::Off => None,
        Tape::Writing(writer) => Some(&mut writer.heard),
        Tape::Reading(reader) => Some(&mut reader.heard),
    }
}

pub(super) fn add_to_linker(linker: &mut Linker<ModuleCtx>) -> Result<(), Error> {
    linker.func_wrap("nautra_kernel", "slice_ended", |mut caller: Caller<'_, ModuleCtx>, bursts: i64, ran: i64| -> Result<i64, Error> {
        match &mut caller.data_mut().tape {
            Tape::Off => {}
            Tape::Writing(writer) => writer.slice(bursts, ran),
            Tape::Reading(reader) => reader.slice(bursts, ran)?,
        }
        Ok(0)
    })?;
    linker.func_wrap("nautra_kernel", "slice_next", |caller: Caller<'_, ModuleCtx>| -> i64 {
        match &caller.data().tape {
            Tape::Reading(reader) => reader.next_slice(),
            _ => -1,
        }
    })?;
    linker.func_wrap("nautra_kernel", "tell", |mut caller: Caller<'_, ModuleCtx>, size: i64, buffer: i32| -> Result<i64, Error> {
        if matches!(caller.data().tape, Tape::Writing(_)) {
            let bytes = held(&mut caller, buffer)?;
            if let Tape::Writing(writer) = &mut caller.data_mut().tape {
                writer.answer(WITNESS, size, &bytes);
            }
        }
        Ok(0)
    })?;
    linker.func_wrap("nautra_kernel", "told_size", |caller: Caller<'_, ModuleCtx>| -> i64 {
        match &caller.data().tape {
            Tape::Reading(reader) => match reader.told.front() {
                Some(Told::Answer(WITNESS, size, _)) => *size,
                _ => -1,
            },
            _ => -1,
        }
    })?;
    linker.func_wrap("nautra_kernel", "told", |mut caller: Caller<'_, ModuleCtx>, buffer: i32| -> Result<i64, Error> {
        let Tape::Reading(reader) = &mut caller.data_mut().tape else { return Ok(0) };
        let (_, bytes) = reader.answer(WITNESS)?;
        placed(&mut caller, buffer, 0, &bytes)?;
        Ok(0)
    })?;
    linker.func_wrap("nautra_kernel", "shown", |mut caller: Caller<'_, ModuleCtx>, stream: i64, buffer: i32| -> Result<i64, Error> {
        if caller.data().tape.on() {
            let bytes = held(&mut caller, buffer)?;
            if let Some(heard) = heard_by(&mut caller.data_mut().tape) {
                match stream {
                    1 => heard.out.update(&bytes),
                    2 => heard.err.update(&bytes),
                    _ => heard.did.update(&bytes),
                }
            }
        }
        Ok(0)
    })?;
    Ok(())
}

fn placed(caller: &mut Caller<'_, ModuleCtx>, buffer: i32, at: i64, bytes: &[u8]) -> Result<(), Error> {
    if bytes.is_empty() {
        return Ok(());
    }
    let memory = memory(caller)?;
    let data = memory.data_mut(caller);
    let room = block(data, buffer).and_then(|(base, len)| {
        let at = usize::try_from(at).ok()?;
        (at.checked_add(bytes.len())? <= len).then_some(base + at)
    });
    let Some(from) = room else { return Err(left("a buffer is smaller than what was recorded for it".into())) };
    data[from..from + bytes.len()].copy_from_slice(bytes);
    Ok(())
}

fn number(value: Option<&Val>) -> i64 {
    match value {
        Some(Val::I64(n)) => *n,
        Some(Val::I32(n)) => i64::from(*n),
        _ => 0,
    }
}

async fn answered(caller: &mut Caller<'_, ModuleCtx>, what: usize, original: Func, params: &[Val], results: &mut [Val]) -> Result<(), Error> {
    let (name, gives) = ASKED[what];
    let code = what as u8 + 1;
    let target = gives.map(|(buffer, at)| (number(params.get(buffer)) as i32, at.map_or(0, |at| number(params.get(at)))));
    let result = if caller.data().tape.replays() {
        if name == "signalled" {
            super::kernel_signals::heard();
            if super::kernel_signals::taken() != 0 {
                return Err(left("it was stopped by a signal".into()));
            }
        }
        let Tape::Reading(reader) = &mut caller.data_mut().tape else { return Ok(()) };
        let (result, bytes) = reader.answer(code)?;
        if let Some((buffer, at)) = target {
            placed(caller, buffer, at, &bytes)?;
        }
        result
    } else {
        let memory = memory(caller)?;
        caller.data_mut().memory = Some(memory);
        original.call_async(&mut *caller, params, results).await?;
        let result = number(results.first());
        let bytes = match target {
            Some((buffer, at)) if result > 0 => {
                part(caller, buffer, at, result)?
            }
            _ => Vec::new(),
        };
        if let Tape::Writing(writer) = &mut caller.data_mut().tape {
            writer.answer(code, result, &bytes);
        }
        result
    };
    if name == "net_open" || name == "net_send" {
        let mut did = format!("{name} {} {}\n", number(params.get(if name == "net_open" { 1 } else { 0 })), result).into_bytes();
        did.extend(if name == "net_open" { held(caller, number(params.first()) as i32)? } else { part(caller, number(params.get(1)) as i32, number(params.get(2)), result)? });
        if let Some(heard) = heard_by(&mut caller.data_mut().tape) {
            heard.did.update(&did);
        }
    }
    if let Some(first) = results.first_mut() {
        *first = Val::I64(result);
    }
    Ok(())
}

pub(super) fn listened(linker: &mut Linker<ModuleCtx>, store: &mut Store<ModuleCtx>) -> Result<(), Error> {
    if !store.data().tape.on() {
        return Ok(());
    }
    let missing = |name: &str| Error::msg(format!("the kernel's host has no {name}"));
    linker.allow_shadowing(true);
    for (what, (name, _)) in ASKED.iter().enumerate() {
        let original = linker.get(&mut *store, "nautra_kernel", name).ok().and_then(Extern::into_func).ok_or_else(|| missing(name))?;
        let kind = original.ty(&*store);
        linker.func_new_async("nautra_kernel", name, kind, move |mut caller, params, results| Box::new(async move { answered(&mut caller, what, original, params, results).await }))?;
    }
    linker.func_wrap("wasi_snapshot_preview1", "clock_time_get", |mut caller: Caller<'_, ModuleCtx>, id: i32, _precision: i64, to: i32| -> Result<i32, Error> {
        let Some((id, real)) = usize::try_from(id).ok().and_then(|id| Some((id, now(id)?))) else { return Ok(INVALID) };
        let told = match &mut caller.data_mut().tape {
            Tape::Off => real,
            Tape::Writing(writer) => {
                writer.clock(id, real);
                real
            }
            Tape::Reading(reader) => reader.clock(id)?,
        };
        give(&mut caller, to, &told.to_le_bytes())
    })?;
    linker.func_wrap("wasi_snapshot_preview1", "random_get", |mut caller: Caller<'_, ModuleCtx>, to: i32, len: i32| -> Result<i32, Error> {
        let len = len as u32 as usize;
        let memory = memory(&mut caller)?;
        if (to as u32 as usize).checked_add(len).is_none_or(|end| end > memory.data_size(&caller)) {
            return Ok(BAD_ADDRESS);
        }
        let bytes = match &mut caller.data_mut().tape {
            Tape::Reading(reader) => reader.random(len)?,
            other => {
                let mut bytes = vec![0u8; len];
                ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes).map_err(|_| Error::msg("this machine gives no random bytes"))?;
                if let Tape::Writing(writer) = other {
                    writer.random(&bytes);
                }
                bytes
            }
        };
        give(&mut caller, to, &bytes)
    })?;
    linker.allow_shadowing(false);
    Ok(())
}
