// SPDX-License-Identifier: Apache-2.0
//! A Linux guest (ADR-0010): an image's programs on a Linux kernel compiled
//! to Wasm, which nautra boots in a process of its own, as `nautra __linux`.
//!
//! The guest is given no network device. One pipe, that process's standard
//! input and output, carries everything: the workload's own output, and each
//! connection it opens, by the name it asked for. A connection is read here
//! as HTTP, behind a certificate made for this run where it is HTTPS, and
//! each request goes out through the one place every guest's requests do
//! (outbound.rs). Nothing on the other end of the pipe is trusted.

use std::collections::HashMap;
use std::convert::Infallible;
use std::future::Future;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http::header::{HeaderName, HeaderValue};
use http_body_util::BodyExt;
use hyper::body::{Bytes, Incoming};
use rcgen::{BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use wasmtime_wasi_http::{Error, WasiBody, WasiHttpHooks};

use super::outbound::Outbound;
use super::tools::MAX_BYTES;
use super::window::{Held, Room};
use super::{strings, Limits, EXIT_TIMEOUT};

const MAX_FRAME: usize = 64 << 10;
const MAX_CONNECTIONS: usize = 256;
const MAX_NOISE: usize = 8 << 10;
const DEFAULT_MEMORY_MIB: usize = 512;

type Frames = mpsc::Sender<Vec<u8>>;

/// A connection the guest has open. What comes for it is queued, never waited
/// on, so that one whose server is slow holds up no other; `held` is what
/// keeps that queue to one window.
struct Open {
    feed: mpsc::UnboundedSender<Bytes>,
    held: Arc<Held>,
    room: Arc<Room>,
}

/// A connection's end in this process: what comes of it, and its windows.
struct End {
    id: u32,
    fed: mpsc::UnboundedReceiver<Bytes>,
    held: Arc<Held>,
    room: Arc<Room>,
    frames: Frames,
}

/// The standard streams of a run that is a tool or a check: what it is given
/// to read, and what it wrote, up to as much as is kept of any tool.
pub(super) struct Streams {
    stdin: Vec<u8>,
    out: Mutex<Vec<u8>>,
    err: Mutex<Vec<u8>>,
}

impl Streams {
    pub(super) fn of(stdin: Vec<u8>) -> Streams {
        Streams { stdin, out: Mutex::default(), err: Mutex::default() }
    }

    pub(super) fn written(&self) -> (String, String) {
        let text = |kept: &Mutex<Vec<u8>>| kept.lock().map(|kept| String::from_utf8_lossy(&kept).into_owned()).unwrap_or_default();
        (text(&self.out), text(&self.err))
    }
}

fn keep(kept: &Mutex<Vec<u8>>, body: &[u8]) {
    if let Ok(mut kept) = kept.lock() {
        let room = MAX_BYTES.saturating_sub(kept.len());
        kept.extend(&body[..body.len().min(room)]);
    }
}

pub(super) fn run(request: &Value, limits: &Limits, outbound: Outbound, streams: Option<&Streams>) -> Result<Value, String> {
    let timeout = limits.timeout_ms;
    wasmtime_wasi::runtime::in_tokio(async {
        let running = supervise(request, limits, outbound, streams);
        if timeout == 0 {
            return running.await;
        }
        match tokio::time::timeout(Duration::from_millis(timeout), running).await {
            Ok(ended) => ended,
            Err(_) => Ok(json!({ "exit_code": EXIT_TIMEOUT, "error": format!("stopped: the run passed its {timeout} ms deadline") })),
        }
    })
}

/// What a guest is made of. One goes on only from a guest made of the same.
fn machine(disk: &str, limits: &Limits) -> [String; 7] {
    let memory = if limits.memory_bytes == 0 { DEFAULT_MEMORY_MIB } else { limits.memory_bytes.div_ceil(1 << 20) };
    ["--distro", "none", "--disk-snapshot", "--mem", &memory.to_string(), "--disk", disk].map(str::to_owned)
}

fn arguments(request: &Value, limits: &Limits) -> Result<(Vec<String>, Vec<Value>), String> {
    let linux = &request["linux"];
    let disk = request["path"].as_str().unwrap_or("");
    let helper = linux["helper"].as_str().unwrap_or("");
    let ready = linux["ready"].as_str().filter(|ready| !ready.is_empty());
    let mut args = vec![if ready.is_some() { "join" } else { "pipe" }.to_owned()];
    args.extend(machine(disk, limits));
    match ready {
        Some(ready) => args.extend(["--from", ready, "--port", HELPER_PORT].map(str::to_owned)),
        None => args.extend(["-m".to_owned(), format!("{helper}:/nautra/bin:ro")]),
    }
    let mut mounts = Vec::new();
    for (at, mount) in request["mounts"].as_array().into_iter().flatten().enumerate() {
        let (Some(host), Some(guest)) = (mount["host"].as_str(), mount["guest"].as_str()) else { continue };
        let host = std::fs::canonicalize(host).map_err(|error| format!("cannot mount '{host}': {error}"))?;
        let host = host.to_str().filter(|host| !host.contains(':')).ok_or_else(|| format!("cannot mount '{}' in a Linux guest: its path holds a ':'", host.display()))?.to_owned();
        let mode = if mount["readonly"].as_bool().unwrap_or(true) { "ro" } else { "rw" };
        args.extend(["-m".to_owned(), format!("{host}:/nautra/mounts/{at}:{mode}")]);
        mounts.push(json!({ "from": format!("/nautra/mounts/{at}"), "to": guest }));
    }
    if ready.is_none() {
        args.extend(["--".to_owned(), "/nautra/bin/nautra-guest".to_owned()]);
    }
    Ok((args, mounts))
}

fn own_program() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("cannot find nautra's own binary to run a Linux guest: {error}"))
}

pub fn linux_id() -> String {
    let Ok(program) = own_program() else { return String::new() };
    let Ok(about) = std::fs::metadata(&program) else { return String::new() };
    let changed = about.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |at| at.as_nanos());
    format!("{}\n{}\n{changed}", program.display(), about.len())
}

const PASSED_ON: [&str; 4] = ["PATH", "HOME", "TMPDIR", "XDG_CACHE_HOME"];

fn passed_on() -> impl Iterator<Item = (&'static str, std::ffi::OsString)> {
    PASSED_ON.into_iter().filter_map(|name| std::env::var_os(name).map(|value| (name, value)))
}

/// Makes a disk of an image's layers. They are read as archives by the helper
/// in a guest, and by nothing on this machine.
pub(super) fn unpack(request: &Value) -> Result<Value, String> {
    let linux = &request["linux"];
    let text = |key: &str| linux[key].as_str().unwrap_or("").to_owned();
    let mut command = std::process::Command::new(own_program()?);
    command.args(["__linux", "exec", "--distro", "none", "--mem", &DEFAULT_MEMORY_MIB.to_string(), "--disk", request["path"].as_str().unwrap_or("")]);
    command.args(["-m", &format!("{}:/nautra/layers:ro", text("blobs")), "-m", &format!("{}:/nautra/plain:ro", text("plain")), "-m", &format!("{}:/nautra/bin:ro", text("helper"))]);
    command.args(["--", "/nautra/bin/nautra-guest", "unpack"]);
    command.args(strings(&linux["unpack"]).iter().map(|layer| format!("/nautra/{layer}")));
    let ended = command.env_clear().envs(passed_on()).stdin(Stdio::null()).output().map_err(|error| format!("cannot start the Linux guest: {error}"))?;
    if ended.status.success() {
        return Ok(json!({ "exit_code": 0 }));
    }
    let said = String::from_utf8_lossy(&ended.stderr);
    Err(said.lines().rfind(|line| !line.trim().is_empty()).unwrap_or("the guest ended without saying why").to_owned())
}

/// Where the helper waits in a guest that is ready (`guest/linux/wait.go`).
const HELPER_PORT: &str = "900";

/// Puts the helper in the guest's memory, and leaves it waiting there.
const LEAVE_WAITING: &str = "umask 077 && cat > /run/nautra-guest && chmod 700 /run/nautra-guest && exec /run/nautra-guest wait \"$@\"";

/// Boots a guest with a disk and leaves the helper waiting in it, with the
/// program of the runs to come where `starts` says one, and writes the guest
/// to a file. Nothing else of a run is given to it: no directory, no
/// certificate and no secret.
pub(super) fn make_ready(request: &Value, limits: &Limits) -> Result<Value, String> {
    let linux = &request["linux"];
    let text = |key: &str| linux[key].as_str().unwrap_or("");
    let helper = std::fs::File::open(Path::new(text("helper")).join("nautra-guest")).map_err(|error| format!("the Linux guest's helper, nautra-guest, cannot be read: {error}"))?;
    let mut command = std::process::Command::new(own_program()?);
    command.args(["__linux", "checkpoint"]).args(machine(request["path"].as_str().unwrap_or(""), limits)).args(["--output", text("make_ready"), "--stdin", "--", "sh", "-c", LEAVE_WAITING, "sh"]);
    command.args(Some(text("starts")).filter(|starts| !starts.is_empty()));
    let ended = command.env_clear().envs(passed_on()).stdin(helper).output().map_err(|error| format!("cannot start the Linux guest: {error}"))?;
    if ended.status.success() {
        return Ok(json!({ "exit_code": 0 }));
    }
    let said = String::from_utf8_lossy(&ended.stderr);
    let why = said.lines().find_map(|line| line.strip_prefix("nautra-guest: ")).or(said.lines().last()).unwrap_or("it did not say why");
    Err(why.to_owned())
}

async fn supervise(request: &Value, limits: &Limits, outbound: Outbound, streams: Option<&Streams>) -> Result<Value, String> {
    let linux = &request["linux"];
    if !Path::new(linux["helper"].as_str().unwrap_or("")).join("nautra-guest").is_file() {
        return Err("the Linux guest's helper, nautra-guest, is not there".into());
    }
    let (args, mounts) = arguments(request, limits)?;
    let mut command = tokio::process::Command::new(own_program()?);
    command.arg("__linux").args(args).env_clear().envs(passed_on()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| format!("cannot start the Linux guest: {error}"))?;
    let (Some(stdin), Some(mut stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Err("the Linux guest was started without its pipes".into());
    };
    let noise = Arc::new(Mutex::new(Vec::new()));
    tokio::spawn(keep_noise(stderr, noise.clone()));
    let frames = write_frames(super::pipes::opened(stdin));

    let warm = linux["warm"] == json!(true);
    let authority = Arc::new(Authority::new()?);
    let config = json!({
        "ca": authority.pem,
        "env": request["env"],
        "args": strings(&request["args"]).into_iter().skip(1).collect::<Vec<_>>(),
        "user": linux["user"],
        "workdir": linux["workdir"],
        "mounts": mounts,
        "ports": linux["ports"],
        "stdin": streams.is_some() || warm || request["stdin"] == json!(true),
    });
    send(&frames, b'G', 0, config.to_string().as_bytes()).await;
    let typed = Arc::new(Room::new());
    if let Some(streams) = streams {
        tokio::spawn(forward_bytes(frames.clone(), typed.clone(), streams.stdin.clone()));
    } else if request["stdin"].as_bool().unwrap_or(false) {
        forward_stdin(frames.clone(), typed.clone());
    } else if warm {
        send(&frames, b'E', 0, b"").await;
    }

    let gate = Arc::new(Gate { outbound: Mutex::new(outbound), authority, scrubs: request["secrets"].as_array().is_some_and(|secrets| !secrets.is_empty()) });
    let mut open: HashMap<u32, Open> = HashMap::new();
    loop {
        let Some((kind, id, body)) = receive(&mut stdout).await else {
            let said = noise.lock().map(|noise| String::from_utf8_lossy(&noise).trim().to_owned()).unwrap_or_default();
            return Err(format!("the Linux guest ended without saying how: {}", said.lines().last().unwrap_or("nothing on its standard error")));
        };
        match kind {
            b'1' => match streams {
                Some(streams) => keep(&streams.out, &body),
                None => {
                    let mut out = std::io::stdout();
                    let _ = out.write_all(&body).and_then(|()| out.flush());
                }
            },
            b'2' => match streams {
                Some(streams) => keep(&streams.err, &body),
                None => {
                    let _ = std::io::stderr().write_all(&body);
                }
            },
            b'X' => return Ok(json!({ "exit_code": id })),
            b'O' => {
                open.retain(|_, connection| !connection.room.is_closed());
                let destination = std::str::from_utf8(&body).ok().and_then(|text| text.rsplit_once(':')).and_then(|(name, port)| Some((name.to_owned(), port.parse::<u16>().ok()?)));
                match destination {
                    Some((name, port)) if open.len() < MAX_CONNECTIONS && !open.contains_key(&id) => {
                        let (feed, fed) = mpsc::unbounded_channel();
                        let (held, room) = (Arc::new(Held::default()), Arc::new(Room::new()));
                        open.insert(id, Open { feed, held: held.clone(), room: room.clone() });
                        tokio::spawn(connection(gate.clone(), name, port, End { id, fed, held, room, frames: frames.clone() }));
                    }
                    _ => send(&frames, b'C', id, b"").await,
                }
            }
            b'D' => {
                if let Some(connection) = open.get(&id) {
                    if !connection.held.came(body.len()) {
                        return Err("the Linux guest's helper sent more than it was given room for".into());
                    }
                    // A server may answer without reading all it was sent:
                    // the rest goes nowhere, and the answer is still passed
                    // on, so the connection stays until that has ended.
                    let _ = connection.feed.send(body);
                }
            }
            b'W' => {
                let taken = body.as_ref().try_into().map_or(0, u32::from_be_bytes) as usize;
                if id == 0 {
                    typed.give(taken);
                } else if let Some(connection) = open.get(&id) {
                    connection.room.give(taken);
                }
            }
            b'C' => {
                if let Some(connection) = open.remove(&id) {
                    connection.room.close();
                }
            }
            _ => return Err("the Linux guest's helper sent what is not a message".into()),
        }
    }
}

async fn receive(from: &mut (impl AsyncRead + Unpin)) -> Option<(u8, u32, Bytes)> {
    let mut head = [0; 9];
    from.read_exact(&mut head).await.ok()?;
    let id = u32::from_be_bytes([head[1], head[2], head[3], head[4]]);
    let length = u32::from_be_bytes([head[5], head[6], head[7], head[8]]) as usize;
    if length > MAX_FRAME {
        return Some((0, id, Bytes::new()));
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body).await.ok()?;
    Some((head[0], id, body.into()))
}

async fn send(frames: &Frames, kind: u8, id: u32, body: &[u8]) {
    let mut pieces: Vec<&[u8]> = body.chunks(MAX_FRAME).collect();
    if pieces.is_empty() {
        pieces.push(b"");
    }
    for piece in pieces {
        let mut frame = Vec::with_capacity(9 + piece.len());
        frame.push(kind);
        frame.extend(id.to_be_bytes());
        frame.extend((piece.len() as u32).to_be_bytes());
        frame.extend(piece);
        if frames.send(frame).await.is_err() {
            return;
        }
    }
}

fn write_frames(mut to: impl AsyncWrite + Unpin + Send + 'static) -> Frames {
    let (frames, mut written) = mpsc::channel::<Vec<u8>>(16);
    tokio::spawn(async move {
        while let Some(frame) = written.recv().await {
            let mut write = std::pin::pin!(async {
                to.write_all(&frame).await?;
                to.flush().await
            });
            let written: std::io::Result<()> = std::future::poll_fn(|context| super::pipes::may_fail(|| write.as_mut().poll(context))).await;
            if written.is_err() {
                return;
            }
        }
    });
    frames
}

async fn forward_bytes(frames: Frames, room: Arc<Room>, bytes: Vec<u8>) {
    let mut rest = bytes.as_slice();
    while !rest.is_empty() {
        let Some(taken) = room.take(rest.len().min(MAX_FRAME)).await else { return };
        let (piece, after) = rest.split_at(taken);
        send(&frames, b'I', 0, piece).await;
        rest = after;
    }
    send(&frames, b'E', 0, b"").await;
}

fn forward_stdin(frames: Frames, room: Arc<Room>) {
    let runtime = tokio::runtime::Handle::current();
    std::thread::spawn(move || {
        use std::io::Read;
        let mut buffer = vec![0; MAX_FRAME];
        loop {
            let Some(most) = runtime.block_on(room.take(MAX_FRAME)) else { return };
            let read = std::io::stdin().read(&mut buffer[..most]).unwrap_or(0);
            room.give(most - read);
            let mut frame = vec![if read == 0 { b'E' } else { b'I' }, 0, 0, 0, 0];
            frame.extend((read as u32).to_be_bytes());
            frame.extend(&buffer[..read]);
            if frames.blocking_send(frame).is_err() || read == 0 {
                return;
            }
        }
    });
}

async fn keep_noise(mut from: impl AsyncRead + Unpin, kept: Arc<Mutex<Vec<u8>>>) {
    let mut buffer = [0; 1024];
    while let Ok(read @ 1..) = from.read(&mut buffer).await {
        if let Ok(mut kept) = kept.lock() {
            kept.extend(&buffer[..read]);
            let over = kept.len().saturating_sub(MAX_NOISE);
            kept.drain(..over);
        }
    }
}

struct Gate {
    outbound: Mutex<Outbound>,
    authority: Arc<Authority>,
    scrubs: bool,
}

pub(super) struct Kept {
    gate: Arc<Gate>,
}

impl Kept {
    pub(super) fn of(outbound: Outbound, scrubs: bool) -> Result<Kept, String> {
        Ok(Kept { gate: Arc::new(Gate { outbound: Mutex::new(outbound), authority: Arc::new(Authority::new()?), scrubs }) })
    }

    pub(super) fn pem(&self) -> &str {
        &self.gate.authority.pem
    }

    pub(super) fn serve(&self, name: String, port: u16, near: tokio::io::DuplexStream) {
        tokio::spawn(serve_stream(self.gate.clone(), name, port, near));
    }
}

async fn serve_stream(gate: Arc<Gate>, name: String, port: u16, near: tokio::io::DuplexStream) {
    let (mut from, to) = tokio::io::split(near);
    let mut first = [0u8; 1];
    let Ok(1) = from.read(&mut first).await else { return };
    let secure = first[0] == 0x16;
    let stream = tokio::io::join(std::io::Cursor::new(vec![first[0]]).chain(from), to);
    if !secure {
        return converse(gate, stream, name, port, false).await;
    }
    let Ok(config) = gate.authority.server(&name) else { return };
    let Ok(stream) = tokio_rustls::TlsAcceptor::from(config).accept(stream).await else { return };
    if stream.get_ref().1.server_name().is_none_or(|asked| same_name(asked, &name)) {
        converse(gate, stream, name, port, true).await;
    }
}

async fn connection(gate: Arc<Gate>, name: String, port: u16, end: End) {
    let End { id, mut fed, held, room, frames } = end;
    let Some(first) = fed.recv().await else { return };
    let secure = first.first() == Some(&0x16);
    let (near, far) = tokio::io::duplex(MAX_FRAME);
    let (mut from_host, mut to_host) = tokio::io::split(far);
    let telling = frames.clone();
    tokio::spawn(async move {
        let mut next = Some(first);
        while let Some(piece) = next {
            if to_host.write_all(&piece).await.is_err() {
                return;
            }
            if let Some(taken) = held.took(piece.len()) {
                send(&telling, b'W', id, &taken.to_be_bytes()).await;
            }
            next = fed.recv().await;
        }
        let _ = to_host.shutdown().await;
    });
    tokio::spawn(async move {
        let mut buffer = vec![0; MAX_FRAME];
        while let Some(most) = room.take(MAX_FRAME).await {
            let Ok(read @ 1..) = from_host.read(&mut buffer[..most]).await else { break };
            room.give(most - read);
            send(&frames, b'D', id, &buffer[..read]).await;
        }
        room.close();
        send(&frames, b'C', id, b"").await;
    });
    if !secure {
        return converse(gate, near, name, port, false).await;
    }
    let Ok(config) = gate.authority.server(&name) else { return };
    let Ok(stream) = tokio_rustls::TlsAcceptor::from(config).accept(near).await else { return };
    if stream.get_ref().1.server_name().is_none_or(|asked| same_name(asked, &name)) {
        converse(gate, stream, name, port, true).await;
    }
}

async fn converse(gate: Arc<Gate>, stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static, name: String, port: u16, secure: bool) {
    let name = Arc::new(name);
    let service = hyper::service::service_fn(move |request| answer(gate.clone(), name.clone(), port, secure, request));
    let _ = hyper::server::conn::http1::Builder::new().serve_connection(hyper_util::rt::TokioIo::new(stream), service).await;
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim_end_matches('.').eq_ignore_ascii_case(b.trim_end_matches('.'))
}

const HOP_BY_HOP: [&str; 8] = ["connection", "keep-alive", "proxy-authorization", "proxy-connection", "te", "trailer", "transfer-encoding", "upgrade"];

async fn answer(gate: Arc<Gate>, name: Arc<String>, port: u16, secure: bool, request: hyper::Request<Incoming>) -> Result<http::Response<WasiBody>, Infallible> {
    let (mut parts, body) = request.into_parts();
    let asked = parts.headers.get(http::header::HOST).and_then(|host| host.to_str().ok()).unwrap_or("");
    let asked = asked.strip_suffix(&format!(":{port}")).unwrap_or(asked);
    if !same_name(asked, &name) {
        return Ok(said(421, "the request names another host than its connection"));
    }
    let authority = if port == if secure { 443 } else { 80 } { name.to_string() } else { format!("{name}:{port}") };
    let target = parts.uri.path_and_query().map_or("/", |target| target.as_str()).to_owned();
    let uri = http::Uri::builder().scheme(if secure { "https" } else { "http" }).authority(authority.as_str()).path_and_query(target).build();
    let (Ok(uri), Ok(host)) = (uri, HeaderValue::from_str(&authority)) else { return Ok(said(400, "the request's target is not one")) };
    parts.uri = uri;
    parts.version = http::Version::HTTP_11;
    for header in HOP_BY_HOP {
        parts.headers.remove(header);
    }
    parts.headers.insert(http::header::HOST, host);
    parts.headers.remove(http::header::CONTENT_LENGTH);
    let head_only = parts.method == http::Method::HEAD;
    let body = body.map_err(Error::from).boxed_unsync();
    let sending = match gate.outbound.lock() {
        Ok(mut outbound) => outbound.send_request(http::Request::from_parts(parts, body), None, Box::new(async { Ok(()) })),
        Err(_) => return Ok(said(500, "nautra failed on another request")),
    };
    match Box::into_pin(sending).await {
        Ok((mut response, io)) => {
            tokio::spawn(async move {
                let _ = Box::into_pin(io).await;
            });
            for header in HOP_BY_HOP {
                response.headers_mut().remove(header);
            }
            if gate.scrubs && !head_only {
                response.headers_mut().remove(http::header::CONTENT_LENGTH);
            }
            Ok(response)
        }
        Err(Error::HttpRequestDenied) => Ok(said(403, "this run's grants do not let the request go out; --audit says why")),
        Err(error) => Ok(said(502, &format!("the request failed: {error}"))),
    }
}

fn said(status: u16, why: &str) -> http::Response<WasiBody> {
    let body = http_body_util::Full::new(Bytes::from(format!("nautra: {why}\n"))).map_err(|never| match never {}).boxed_unsync();
    let mut response = http::Response::new(body);
    *response.status_mut() = http::StatusCode::from_u16(status).unwrap_or(http::StatusCode::BAD_GATEWAY);
    response.headers_mut().insert(HeaderName::from_static("content-type"), HeaderValue::from_static("text/plain"));
    response
}

struct Authority {
    pem: String,
    certificate: rcgen::Certificate,
    key: KeyPair,
    made: Mutex<HashMap<String, Arc<rustls::ServerConfig>>>,
}

impl Authority {
    fn new() -> Result<Authority, String> {
        let wrong = |error: rcgen::Error| format!("cannot make this run's certificate: {error}");
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(wrong)?;
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        params.distinguished_name.push(DnType::CommonName, "nautra, this run only");
        let certificate = params.self_signed(&key).map_err(wrong)?;
        Ok(Authority { pem: certificate.pem(), certificate, key, made: Mutex::default() })
    }

    fn server(&self, name: &str) -> Result<Arc<rustls::ServerConfig>, String> {
        let name = name.trim_end_matches('.').to_ascii_lowercase();
        let mut made = self.made.lock().map_err(|error| error.to_string())?;
        if let Some(config) = made.get(&name) {
            return Ok(config.clone());
        }
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(|error| error.to_string())?;
        let mut params = CertificateParams::new(vec![name.clone()]).map_err(|error| error.to_string())?;
        params.distinguished_name.push(DnType::CommonName, "nautra");
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params.use_authority_key_identifier_extension = true;
        let leaf = params.signed_by(&key, &self.certificate, &self.key).map_err(|error| error.to_string())?;
        let private = rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der());
        let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|error| error.to_string())?
            .with_no_client_auth()
            .with_single_cert(vec![leaf.der().clone()], private.into())
            .map_err(|error| error.to_string())?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let config = Arc::new(config);
        if made.len() >= MAX_CONNECTIONS {
            made.clear();
        }
        made.insert(name, config.clone());
        Ok(config)
    }
}
