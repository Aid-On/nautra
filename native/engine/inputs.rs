// SPDX-License-Identifier: Apache-2.0

use std::collections::VecDeque;
use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context as Waiting, Poll};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use hyper::body::Bytes;
use ring::digest::{digest, Context, SHA256};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use wasmtime_wasi::cli::{IsTerminal, StdinStream, StdoutStream};
use wasmtime_wasi::clocks::{monotonic_clock, wall_clock, HostMonotonicClock, HostWallClock};
use wasmtime_wasi::p2::{OutputStream, Pollable, StreamResult};
use wasmtime_wasi::WasiCtxBuilder;

use super::journal::Journal;

const CLOCKS: [&str; 2] = ["wall", "monotonic"];
const WALL: usize = 0;
const MONOTONIC: usize = 1;
pub(super) const OUTPUTS: [&str; 2] = ["stdout", "stderr"];
const HELD: usize = 4096;

pub(super) struct Inputs {
    seed: [u8; 32],
    resolution: [u64; 2],
    terminal: [bool; 3],
    placeholders: Vec<(String, String)>,
    clocks: [Clock; 2],
    stdin: VecDeque<Vec<u8>>,
    stdin_ended: bool,
    said: [Context; 2],
    recorded: Option<[String; 2]>,
}

#[derive(Default)]
struct Clock {
    told: VecDeque<u64>,
    fresh: Vec<u64>,
    last: u64,
    ahead: Option<i128>,
}

pub(super) enum Heard {
    Told(Vec<u8>),
    Ended,
    Live,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn placeholders(request: &Value) -> Vec<(String, String)> {
    let secrets = request["secrets"].as_array().into_iter().flatten();
    secrets.filter_map(|secret| Some((secret["name"].as_str()?.to_owned(), secret["placeholder"].as_str()?.to_owned()))).collect()
}

fn start(request: &Value) -> String {
    let mut start = json!([request["args"], request["env"], request["stdin"]]).to_string();
    for (name, placeholder) in placeholders(request) {
        start = start.replace(&placeholder, &format!("the secret {name}"));
    }
    hex(digest(&SHA256, start.as_bytes()).as_ref())
}

impl Inputs {
    fn new(seed: [u8; 32], resolution: [u64; 2], terminal: [bool; 3], placeholders: Vec<(String, String)>) -> Inputs {
        Inputs {
            seed,
            resolution,
            terminal,
            placeholders,
            clocks: Default::default(),
            stdin: VecDeque::new(),
            stdin_ended: false,
            said: [Context::new(&SHA256), Context::new(&SHA256)],
            recorded: None,
        }
    }

    pub(super) fn begin(request: &Value) -> Result<(Inputs, Value), String> {
        let mut drawn = [0; 32];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut drawn).map_err(|_| "this machine gives no random bytes")?;
        let written = hex(&drawn);
        let seed = digest(&SHA256, written.as_bytes()).as_ref().try_into().unwrap_or_default();
        let resolution = [wall_clock().resolution().as_nanos() as u64, monotonic_clock().resolution()];
        let terminal = [
            request["stdin"] == json!(true) && io::IsTerminal::is_terminal(&io::stdin()),
            io::IsTerminal::is_terminal(&io::stdout()),
            io::IsTerminal::is_terminal(&io::stderr()),
        ];
        let placeholders = placeholders(request);
        let header = json!({ "seed": written, "resolution": resolution, "terminal": terminal, "secrets": placeholders, "start": start(request) });
        Ok((Inputs::new(seed, resolution, terminal, placeholders), header))
    }

    pub(super) fn recorded(header: &Value, request: &Value) -> Result<Inputs, String> {
        if header["start"] != json!(start(request)) {
            return Err("this run's arguments or environment are not the ones that were recorded".into());
        }
        let unreadable = |_| "the first line of this record cannot be read".to_owned();
        let seed: String = serde_json::from_value(header["seed"].clone()).map_err(unreadable)?;
        Ok(Inputs::new(
            digest(&SHA256, seed.as_bytes()).as_ref().try_into().unwrap_or_default(),
            serde_json::from_value(header["resolution"].clone()).map_err(unreadable)?,
            serde_json::from_value(header["terminal"].clone()).map_err(unreadable)?,
            serde_json::from_value(header["secrets"].clone()).map_err(unreadable)?,
        ))
    }

    pub(super) fn load(&mut self, entry: &Value) {
        for (clock, name) in self.clocks.iter_mut().zip(CLOCKS) {
            clock.told.extend(entry[name].as_array().into_iter().flatten().filter_map(Value::as_u64));
        }
        if let Some(text) = entry["stdin"].as_str() {
            self.stdin.extend(STANDARD.decode(text));
        }
        self.stdin_ended |= entry["stdin_ended"] == json!(true);
        if let (Some(out), Some(err)) = (entry["stdout"].as_str(), entry["stderr"].as_str()) {
            self.recorded = Some([out.to_owned(), err.to_owned()]);
        }
    }

    pub(super) fn as_it_was(&self, mut request: Value) -> Value {
        for (name, now) in placeholders(&request) {
            let Some((_, then)) = self.placeholders.iter().find(|(recorded, _)| *recorded == name) else { continue };
            for field in ["args", "env", "secrets"] {
                replace(&mut request[field], &now, then);
            }
        }
        request
    }

    pub(super) fn clock(&mut self, which: usize, now: u64, replays: bool) -> (u64, Option<String>) {
        let clock = &mut self.clocks[which];
        if let Some(told) = clock.told.pop_front() {
            clock.last = told;
            return (told, None);
        }
        let last = clock.last;
        let ahead = *clock.ahead.get_or_insert(if which == MONOTONIC && last > 0 { i128::from(last) - i128::from(now) } else { 0 });
        let time = u64::try_from(i128::from(now) + ahead).unwrap_or(last);
        if replays {
            return (time, Some(format!("it read the {} clock more often than the recorded run", CLOCKS[which])));
        }
        clock.last = time;
        clock.fresh.push(time);
        (time, None)
    }

    pub(super) fn full(&self) -> bool {
        self.clocks.iter().any(|clock| clock.fresh.len() >= HELD)
    }

    pub(super) fn fresh(&mut self) -> Option<Value> {
        let mut line = serde_json::Map::new();
        for (clock, name) in self.clocks.iter_mut().zip(CLOCKS) {
            if !clock.fresh.is_empty() {
                line.insert(name.into(), json!(std::mem::take(&mut clock.fresh)));
            }
        }
        (!line.is_empty()).then_some(Value::Object(line))
    }

    pub(super) fn heard(&mut self, room: usize, replays: bool) -> Heard {
        if let Some(mut chunk) = self.stdin.pop_front() {
            if chunk.len() > room {
                self.stdin.push_front(chunk.split_off(room));
            }
            return Heard::Told(chunk);
        }
        if self.stdin_ended || replays {
            Heard::Ended
        } else {
            Heard::Live
        }
    }

    pub(super) fn hears(&mut self, bytes: &[u8]) -> Option<Value> {
        if bytes.is_empty() {
            return (!std::mem::replace(&mut self.stdin_ended, true)).then(|| json!({ "stdin_ended": true }));
        }
        Some(json!({ "stdin": STANDARD.encode(bytes) }))
    }

    pub(super) fn says(&mut self, which: usize, bytes: &[u8]) {
        self.said[which].update(bytes);
    }

    pub(super) fn said(&self) -> [String; 2] {
        self.said.each_ref().map(|said| format!("sha256:{}", hex(said.clone().finish().as_ref())))
    }

    pub(super) fn matches(&self) -> Result<(), String> {
        for (clock, name) in self.clocks.iter().zip(CLOCKS) {
            if !clock.told.is_empty() {
                return Err(format!("it read the {name} clock less often than the recorded run"));
            }
        }
        let recorded = self.recorded.as_ref().ok_or("the record does not say what the run wrote")?;
        for ((now, then), name) in self.said().iter().zip(recorded).zip(OUTPUTS) {
            if now != then {
                return Err(format!("it wrote something else to {name} than the recorded run"));
            }
        }
        Ok(())
    }
}

fn replace(value: &mut Value, now: &str, then: &str) {
    match value {
        Value::String(text) => *text = text.replace(now, then),
        Value::Array(items) => items.iter_mut().for_each(|item| replace(item, now, then)),
        Value::Object(fields) => {
            if let Some(placeholder) = fields.get_mut("placeholder") {
                replace(placeholder, now, then);
            }
        }
        _ => {}
    }
}

pub(super) fn listen(wasi: &mut WasiCtxBuilder, journal: &Arc<Journal>, stdin: bool) {
    let Some((seed, resolution, terminal)) = journal.inputs(|inputs| (inputs.seed, inputs.resolution, inputs.terminal)) else { return };
    wasi.secure_random(Drawn::of(&seed, b"secure"));
    wasi.insecure_random(Drawn::of(&seed, b"insecure"));
    wasi.insecure_random_seed(u128::from_le_bytes(Drawn::of(&seed, b"insecure seed").block()[..16].try_into().unwrap_or_default()));
    wasi.wall_clock(Wall { journal: journal.clone(), clock: wall_clock(), resolution: resolution[WALL] });
    wasi.monotonic_clock(Monotonic { journal: journal.clone(), clock: monotonic_clock(), resolution: resolution[MONOTONIC] });
    if stdin {
        wasi.stdin(Listened { journal: journal.clone(), terminal: terminal[0] });
    }
    wasi.stdout(Told { journal: journal.clone(), which: 0, terminal: terminal[1], to: Box::new(tokio::io::stdout()) });
    wasi.stderr(Told { journal: journal.clone(), which: 1, terminal: terminal[2], to: Box::new(tokio::io::stderr()) });
}

struct Wall {
    journal: Arc<Journal>,
    clock: Box<dyn HostWallClock + Send>,
    resolution: u64,
}

impl HostWallClock for Wall {
    fn resolution(&self) -> Duration {
        Duration::from_nanos(self.resolution)
    }

    fn now(&self) -> Duration {
        Duration::from_nanos(self.journal.clock(WALL, self.clock.now().as_nanos() as u64))
    }
}

struct Monotonic {
    journal: Arc<Journal>,
    clock: Box<dyn HostMonotonicClock + Send>,
    resolution: u64,
}

impl HostMonotonicClock for Monotonic {
    fn resolution(&self) -> u64 {
        self.resolution
    }

    fn now(&self) -> u64 {
        self.journal.clock(MONOTONIC, self.clock.now())
    }
}

struct Drawn {
    key: [u8; 32],
    count: u64,
    left: Vec<u8>,
}

impl Drawn {
    fn of(seed: &[u8; 32], what: &[u8]) -> Drawn {
        let mut key = [0; 32];
        key.copy_from_slice(digest(&SHA256, &[seed.as_slice(), what].concat()).as_ref());
        Drawn { key, count: 0, left: Vec::new() }
    }

    fn block(&mut self) -> Vec<u8> {
        let block = digest(&SHA256, &[self.key.as_slice(), &self.count.to_le_bytes()].concat());
        self.count += 1;
        block.as_ref().to_vec()
    }

    fn fill(&mut self, to: &mut [u8]) {
        for byte in to {
            if self.left.is_empty() {
                self.left = self.block();
            }
            *byte = self.left.pop().unwrap_or_default();
        }
    }
}

impl rand::TryRng for Drawn {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        let mut bytes = [0; 4];
        self.fill(&mut bytes);
        Ok(u32::from_le_bytes(bytes))
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        let mut bytes = [0; 8];
        self.fill(&mut bytes);
        Ok(u64::from_le_bytes(bytes))
    }

    fn try_fill_bytes(&mut self, to: &mut [u8]) -> Result<(), Infallible> {
        self.fill(to);
        Ok(())
    }
}

struct Listened {
    journal: Arc<Journal>,
    terminal: bool,
}

impl IsTerminal for Listened {
    fn is_terminal(&self) -> bool {
        self.terminal
    }
}

impl StdinStream for Listened {
    fn async_stream(&self) -> Box<dyn AsyncRead + Send + Sync> {
        Box::new(Listening { journal: self.journal.clone(), from: Mutex::new(None) })
    }
}

struct Listening {
    journal: Arc<Journal>,
    from: Mutex<Option<Pin<Box<dyn AsyncRead + Send + Sync>>>>,
}

impl AsyncRead for Listening {
    fn poll_read(self: Pin<&mut Self>, waiting: &mut Waiting<'_>, to: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if to.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        match self.journal.heard(to.remaining()) {
            Heard::Told(bytes) => to.put_slice(&bytes),
            Heard::Ended => {}
            Heard::Live => {
                let mut from = self.from.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let from = from.get_or_insert_with(|| Box::into_pin(StdinStream::async_stream(&tokio::io::stdin())));
                let before = to.filled().len();
                match from.as_mut().poll_read(waiting, to) {
                    Poll::Ready(Ok(())) => self.journal.hears(&to.filled()[before..]),
                    other => return other,
                }
            }
        }
        Poll::Ready(Ok(()))
    }
}

struct Told {
    journal: Arc<Journal>,
    which: usize,
    terminal: bool,
    to: Box<dyn StdoutStream>,
}

impl IsTerminal for Told {
    fn is_terminal(&self) -> bool {
        self.terminal
    }
}

impl StdoutStream for Told {
    fn async_stream(&self) -> Box<dyn AsyncWrite + Send + Sync> {
        Box::new(Telling { journal: self.journal.clone(), which: self.which, to: Box::into_pin(self.to.async_stream()) })
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(Writing { journal: self.journal.clone(), which: self.which, to: self.to.p2_stream() })
    }
}

struct Telling {
    journal: Arc<Journal>,
    which: usize,
    to: Pin<Box<dyn AsyncWrite + Send + Sync>>,
}

impl AsyncWrite for Telling {
    fn poll_write(mut self: Pin<&mut Self>, waiting: &mut Waiting<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let wrote = self.to.as_mut().poll_write(waiting, bytes);
        if let Poll::Ready(Ok(count)) = wrote {
            self.journal.says(self.which, &bytes[..count]);
        }
        wrote
    }

    fn poll_flush(mut self: Pin<&mut Self>, waiting: &mut Waiting<'_>) -> Poll<io::Result<()>> {
        self.to.as_mut().poll_flush(waiting)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, waiting: &mut Waiting<'_>) -> Poll<io::Result<()>> {
        self.to.as_mut().poll_shutdown(waiting)
    }
}

struct Writing {
    journal: Arc<Journal>,
    which: usize,
    to: Box<dyn OutputStream>,
}

impl OutputStream for Writing {
    fn write(&mut self, bytes: Bytes) -> StreamResult<()> {
        self.to.write(bytes.clone())?;
        self.journal.says(self.which, &bytes);
        Ok(())
    }

    fn flush(&mut self) -> StreamResult<()> {
        self.to.flush()
    }

    fn check_write(&mut self) -> StreamResult<usize> {
        self.to.check_write()
    }
}

impl Pollable for Writing {
    fn ready<'a, 'b>(&'a mut self) -> Pin<Box<dyn Future<Output = ()> + Send + 'b>>
    where
        'a: 'b,
        Self: 'b,
    {
        self.to.ready()
    }
}
