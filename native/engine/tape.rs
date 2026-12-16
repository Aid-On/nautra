// SPDX-License-Identifier: Apache-2.0

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ring::digest::{digest, Context, SHA256};
use serde_json::{json, Value};
use wasmtime::{Caller, Error, Linker};

use super::translated::memory;
use super::ModuleCtx;

const CLOCK: u8 = 1;
const RANDOM: u8 = 2;
const SLICE: u8 = 3;
const END: u8 = 4;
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
}

pub(super) struct Reader {
    told: VecDeque<Told>,
    slices: VecDeque<(i64, i64)>,
    end: Ending,
    err_compared: bool,
    heard: Heard,
}

struct Ending {
    exit: i64,
    out: [u8; 32],
    err: [u8; 32],
}

struct Heard {
    out: Context,
    err: Context,
}

impl Heard {
    fn new() -> Self {
        Heard { out: Context::new(&SHA256), err: Context::new(&SHA256) }
    }

    fn at(self, exit: i64) -> Ending {
        Ending { exit, out: sum(self.out), err: sum(self.err) }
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
    let some = |name: &str| request[name].as_array().is_some_and(|all| !all.is_empty());
    let given = |name: &str| request[name].as_str().is_some_and(|text| !text.is_empty());
    if captured {
        Some("a run that is a tool or a check")
    } else if request["stdin"] == json!(true) {
        Some("a run that reads standard input (-i)")
    } else if request["mounts"].as_array().map_or(0, Vec::len) > 1 {
        Some("a run with a shared directory or a kept start")
    } else if request["kernel_net"] == json!(true) || some("secrets") || some("auth") || given("listen") {
        Some("a run with a network")
    } else {
        None
    }
}

fn header(request: &Value, kernel: &[u8]) -> Value {
    let talks = ["NAUTRA_KERNEL_TRACE", "NAUTRA_KERNEL_STATS"];
    let start = json!([request["args"], request["memory_bytes"]]).to_string();
    json!({
        "kernel": hex(digest(&SHA256, kernel).as_ref()),
        "processor": std::env::consts::ARCH,
        "start": hex(digest(&SHA256, start.as_bytes()).as_ref()),
        "talks": request["env"].as_array().into_iter().flatten().filter_map(|pair| pair[0].as_str()).filter(|name| talks.contains(name)).collect::<Vec<_>>(),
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

    pub(super) fn signalled(&mut self) -> Result<(), Error> {
        match self {
            Tape::Off => {}
            Tape::Writing(writer) => writer.fail("a signal arrived, and signals are not recorded yet".into()),
            Tape::Reading(_) => return Err(left("a signal arrived".into())),
        }
        Ok(())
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
                END => {
                    let exit = take(&mut rest).ok_or_else(cut)?;
                    let sums: [u8; 64] = rest.try_into().map_err(|_| cut())?;
                    let (mut out, mut err) = ([0; 32], [0; 32]);
                    out.copy_from_slice(&sums[..32]);
                    err.copy_from_slice(&sums[32..]);
                    return Ok(Reader { told, slices, end: Ending { exit, out, err }, err_compared: then["talks"] == now["talks"], heard: Heard::new() });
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
        if self.err_compared && end.err != self.end.err {
            return Err(left("its standard error is not what was recorded".into()));
        }
        if !self.told.is_empty() || !self.slices.is_empty() {
            return Err(left(format!("it ended with {} answer(s) and {} slice(s) of the record unused", self.told.len(), self.slices.len())));
        }
        if !self.err_compared {
            eprintln!("nautra: standard error was not compared: the kernel's own messages were not set the same");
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

fn named(told: Option<Told>) -> String {
    match told {
        None => "nothing more".into(),
        Some(Told::Clock(id, _)) => format!("clock {id}"),
        Some(Told::Random(bytes)) => format!("{} random bytes", bytes.len()),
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
const BAD_FILE: i32 = 8;
const INVALID: i32 = 28;
const IO: i32 = 29;

fn give(caller: &mut Caller<'_, ModuleCtx>, to: i32, bytes: &[u8]) -> Result<i32, Error> {
    let memory = memory(caller)?;
    Ok(if memory.write(caller, to as u32 as usize, bytes).is_ok() { SUCCESS } else { BAD_ADDRESS })
}

fn gathered(data: &[u8], parts: usize, count: usize) -> Option<Vec<u8>> {
    let word = |at: usize| data.get(at..at.checked_add(4)?).and_then(|four| four.try_into().ok()).map(|four| u32::from_le_bytes(four) as usize);
    let mut text = Vec::new();
    for k in 0..count {
        let at = parts.checked_add(k.checked_mul(8)?)?;
        let (from, len) = (word(at)?, word(at + 4)?);
        text.extend_from_slice(data.get(from..from.checked_add(len)?)?);
    }
    Some(text)
}

pub(super) fn add_to_linker(linker: &mut Linker<ModuleCtx>, tape: &Tape) -> Result<(), Error> {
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
    if !tape.on() {
        return Ok(());
    }
    linker.allow_shadowing(true);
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
    linker.func_wrap("wasi_snapshot_preview1", "fd_write", |mut caller: Caller<'_, ModuleCtx>, fd: i32, parts: i32, count: i32, to: i32| -> Result<i32, Error> {
        if fd != 1 && fd != 2 {
            return Ok(BAD_FILE);
        }
        let memory = memory(&mut caller)?;
        let Some(text) = gathered(memory.data(&caller), parts as u32 as usize, count as u32 as usize) else { return Ok(BAD_ADDRESS) };
        let wrote = if fd == 1 {
            let mut out = std::io::stdout().lock();
            out.write_all(&text).and_then(|()| out.flush())
        } else {
            std::io::stderr().write_all(&text)
        };
        let heard = match &mut caller.data_mut().tape {
            Tape::Off => None,
            Tape::Writing(writer) => {
                if let Err(error) = &wrote {
                    writer.fail(format!("the run's output could not be written: {error}"));
                }
                Some(&mut writer.heard)
            }
            Tape::Reading(reader) => Some(&mut reader.heard),
        };
        if let Some(heard) = heard {
            if fd == 1 { &mut heard.out } else { &mut heard.err }.update(&text);
        }
        if wrote.is_err() {
            return Ok(IO);
        }
        give(&mut caller, to, &(text.len() as u32).to_le_bytes())
    })?;
    linker.allow_shadowing(false);
    Ok(())
}
