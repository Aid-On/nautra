// SPDX-License-Identifier: Apache-2.0

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use wasmtime::{Caller, Error, Linker};

use super::translated::memory;
use super::ModuleCtx;

const CLOCK: u8 = 1;
const RANDOM: u8 = 2;
const SLICE: u8 = 3;
const END: u8 = 4;
const MAGIC: &[u8] = b"nautra-tape-1\n";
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
}

#[derive(Debug, PartialEq)]
enum Told {
    Clock(usize, i64),
    Random(Vec<u8>),
}

pub(super) struct Reader {
    told: VecDeque<Told>,
    slices: VecDeque<(i64, i64)>,
}

impl Tape {
    pub(super) fn of_environment() -> Result<Self, String> {
        let named = |name: &str| std::env::var(name).ok().filter(|path| !path.is_empty());
        match (named("NAUTRA_KERNEL_RECORD"), named("NAUTRA_KERNEL_REPLAY")) {
            (None, None) => Ok(Tape::Off),
            (Some(_), Some(_)) => Err("NAUTRA_KERNEL_RECORD and NAUTRA_KERNEL_REPLAY cannot both be set".into()),
            (Some(path), None) => {
                let file = File::create(&path).map_err(|error| format!("cannot write the record {path}: {error}"))?;
                Ok(Tape::Writing(Writer { file, held: MAGIC.to_vec(), last: [0; CLOCKS], failed: None }))
            }
            (None, Some(path)) => {
                let bytes = std::fs::read(&path).map_err(|error| format!("cannot read the record {path}: {error}"))?;
                Reader::of(&bytes).map(Tape::Reading).map_err(|reason| format!("{path}: {reason}"))
            }
        }
    }

    fn on(&self) -> bool {
        !matches!(self, Tape::Off)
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

    fn flushed(&mut self) {
        if self.failed.is_none() {
            if let Err(error) = self.file.write_all(&self.held) {
                self.failed = Some(error.to_string());
            }
        }
        self.held.clear();
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.held.push(END);
        self.flushed();
        if let Some(reason) = &self.failed {
            eprintln!("nautra: the record is not whole and cannot be replayed: {reason}");
        }
    }
}

impl Reader {
    fn of(bytes: &[u8]) -> Result<Self, String> {
        let mut rest = bytes.strip_prefix(MAGIC).ok_or("this is not a record of a Linux run")?;
        let cut = || "the record stops before the run's end".to_string();
        let mut last = [0i64; CLOCKS];
        let mut reader = Reader { told: VecDeque::new(), slices: VecDeque::new() };
        loop {
            let (&kind, after) = rest.split_first().ok_or_else(cut)?;
            rest = after;
            match kind {
                CLOCK => {
                    let (&id, after) = rest.split_first().ok_or_else(cut)?;
                    rest = after;
                    let id = usize::from(id);
                    let moved = take(&mut rest).ok_or_else(cut)?;
                    let now = last.get_mut(id).ok_or("the record names a clock there is not")?;
                    *now = now.wrapping_add(moved);
                    reader.told.push_back(Told::Clock(id, *now));
                }
                RANDOM => {
                    let len = take(&mut rest).and_then(|len| usize::try_from(len).ok()).ok_or_else(cut)?;
                    let given = rest.get(..len).ok_or_else(cut)?;
                    reader.told.push_back(Told::Random(given.to_vec()));
                    rest = &rest[len..];
                }
                SLICE => {
                    let bursts = take(&mut rest).ok_or_else(cut)?;
                    let ran = take(&mut rest).ok_or_else(cut)?;
                    reader.slices.push_back((bursts, ran));
                }
                END if rest.is_empty() => return Ok(reader),
                _ => return Err("the record is damaged".into()),
            }
        }
    }

    fn clock(&mut self, id: usize) -> Result<i64, Error> {
        match self.told.pop_front() {
            Some(Told::Clock(recorded, now)) if recorded == id => Ok(now),
            next => Err(left(&format!("it reads clock {id}, and the record has {}", named(next)))),
        }
    }

    fn random(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        match self.told.pop_front() {
            Some(Told::Random(bytes)) if bytes.len() == len => Ok(bytes),
            next => Err(left(&format!("it asks for {len} random bytes, and the record has {}", named(next)))),
        }
    }

    fn slice(&mut self, bursts: i64, ran: i64) -> Result<(), Error> {
        match self.slices.pop_front() {
            Some(recorded) if recorded == (bursts, ran) => Ok(()),
            recorded => Err(left(&format!("a slice ends at {:?}, and the record has {recorded:?}", (bursts, ran)))),
        }
    }

    fn next_slice(&self) -> i64 {
        self.slices.front().map_or(i64::MAX, |&(bursts, ran)| bursts << 24 | ran)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if !self.told.is_empty() || !self.slices.is_empty() {
            eprintln!("nautra: the run ended with {} answer(s) and {} slice(s) of its record unused", self.told.len(), self.slices.len());
        }
    }
}

fn named(told: Option<Told>) -> String {
    match told {
        None => "nothing more".into(),
        Some(Told::Clock(id, _)) => format!("clock {id}"),
        Some(Told::Random(bytes)) => format!("{} random bytes", bytes.len()),
    }
}

fn left(how: &str) -> Error {
    Error::msg(format!("the run left its record: {how}"))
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
    linker.allow_shadowing(false);
    Ok(())
}
