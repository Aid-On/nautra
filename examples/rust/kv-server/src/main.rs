// SPDX-License-Identifier: Apache-2.0

//! kv-server is a key-value server that listens on a TCP port itself and
//! speaks the Redis protocol, so that the clients there already are can talk
//! to it.
//!
//! ```text
//! cargo build --release --target wasm32-wasip2
//! nautra run --allow-listen 6379 -v ./data:/data kv-server.wasm
//! redis-cli -p 6379 SET port Hakodate
//! ```
//!
//! A workload has no threads, so this is one loop over sockets that do not
//! block: it takes whoever has connected, reads what each client has sent,
//! answers, and sleeps a moment when there was nothing to do.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

/// Where the commands that change something are kept, when /data is there.
const LOG: &str = "/data/kv.log";
/// The longest value or key taken, and the most a client may have sent
/// without finishing a command.
const LONGEST: usize = 1 << 20;
const MOST_UNREAD: usize = 4 << 20;
const MOST_CLIENTS: usize = 256;

type Keys = BTreeMap<Vec<u8>, Vec<u8>>;

struct Client {
    stream: TcpStream,
    unread: Vec<u8>,
    unsent: Vec<u8>,
    leaving: bool,
}

fn main() -> ExitCode {
    let at = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:6379".to_string());
    let listener = match TcpListener::bind(&at) {
        Ok(listener) => listener,
        Err(why) => {
            eprintln!("kv-server: cannot listen on {at}: {why}; a run is given the port with --allow-listen, for example `nautra run --allow-listen 6379 kv-server.wasm`");
            return ExitCode::FAILURE;
        }
    };
    if let Err(why) = listener.set_nonblocking(true) {
        eprintln!("kv-server: {why}");
        return ExitCode::FAILURE;
    }

    let mut keys = Keys::new();
    let mut log = match kept(&mut keys) {
        Ok(log) => log,
        Err(why) => {
            eprintln!("kv-server: {LOG}: {why}");
            return ExitCode::FAILURE;
        }
    };
    let state = match (&log, std::fs::metadata("/data").is_ok()) {
        (Some(_), _) => format!("{} keys from {LOG}, where changes are kept", keys.len()),
        (None, true) => format!("{} keys from {LOG}, which is read-only here: changes are refused", keys.len()),
        (None, false) => "no /data: keys are kept in memory, until the run ends".to_string(),
    };
    println!("kv-server: listening on {at}; {state}");

    let writable = log.is_some() || std::fs::metadata("/data").is_err();
    let mut clients: Vec<Client> = Vec::new();
    let mut quiet = 0u32;
    loop {
        let mut worked = false;
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    worked = true;
                    if clients.len() < MOST_CLIENTS && stream.set_nonblocking(true).is_ok() {
                        clients.push(Client { stream, unread: Vec::new(), unsent: Vec::new(), leaving: false });
                    }
                }
                Err(why) if why.kind() == ErrorKind::WouldBlock => break,
                Err(why) => {
                    eprintln!("kv-server: accept: {why}");
                    return ExitCode::FAILURE;
                }
            }
        }
        for client in &mut clients {
            worked |= take(client);
            while !client.leaving {
                match command(&client.unread) {
                    Parsed::More => break,
                    Parsed::Wrong(why) => {
                        client.unsent.extend_from_slice(format!("-ERR {why}\r\n").as_bytes());
                        client.leaving = true;
                    }
                    Parsed::Whole(words, used) => {
                        client.unread.drain(..used);
                        if !words.is_empty() {
                            let (answer, leaving) = answer(&mut keys, &mut log, writable, &words);
                            client.unsent.extend_from_slice(&answer);
                            client.leaving = leaving;
                        }
                    }
                }
            }
            worked |= give(client);
            // A client that asks and never reads its answers is let go.
            if client.unsent.len() > 4 * MOST_UNREAD {
                client.leaving = true;
                client.unsent.clear();
            }
        }
        clients.retain(|client| !(client.leaving && client.unsent.is_empty()));
        // Nothing to do: wait a moment, longer the longer it has been quiet.
        quiet = if worked { 0 } else { quiet.saturating_add(1) };
        if !worked {
            std::thread::sleep(Duration::from_millis(if quiet < 200 { 1 } else { 20 }));
        }
    }
}

/// Reads what a client has sent so far. Says whether there was anything.
fn take(client: &mut Client) -> bool {
    let mut buffer = [0u8; 16 * 1024];
    let mut any = false;
    loop {
        match client.stream.read(&mut buffer) {
            Ok(0) => {
                client.leaving = true;
                return any;
            }
            Ok(n) => {
                any = true;
                client.unread.extend_from_slice(&buffer[..n]);
                if client.unread.len() > MOST_UNREAD {
                    client.unsent.extend_from_slice(b"-ERR too much sent without a whole command\r\n");
                    client.leaving = true;
                    return any;
                }
            }
            Err(why) if why.kind() == ErrorKind::WouldBlock => return any,
            Err(why) if why.kind() == ErrorKind::Interrupted => {}
            Err(_) => {
                client.leaving = true;
                client.unsent.clear();
                return any;
            }
        }
    }
}

/// Sends as much of a client's answers as it takes now.
fn give(client: &mut Client) -> bool {
    let mut any = false;
    while !client.unsent.is_empty() {
        match client.stream.write(&client.unsent) {
            Ok(0) => break,
            Ok(n) => {
                any = true;
                client.unsent.drain(..n);
            }
            Err(why) if why.kind() == ErrorKind::WouldBlock => break,
            Err(why) if why.kind() == ErrorKind::Interrupted => {}
            Err(_) => {
                client.leaving = true;
                client.unsent.clear();
                break;
            }
        }
    }
    any
}

enum Parsed {
    /// The command is not all here yet.
    More,
    /// A command's words, and how many bytes it was.
    Whole(Vec<Vec<u8>>, usize),
    Wrong(&'static str),
}

/// The first command in what a client has sent: an array of bulk strings, as
/// a Redis client writes it, or one line of words, as a person types it.
fn command(unread: &[u8]) -> Parsed {
    let Some((first, mut at)) = line(unread, 0) else {
        return if unread.len() > LONGEST { Parsed::Wrong("a line that long is not a command") } else { Parsed::More };
    };
    if first.first() != Some(&b'*') {
        let words = first.split(|byte| byte.is_ascii_whitespace()).filter(|word| !word.is_empty()).map(<[u8]>::to_vec).collect();
        return Parsed::Whole(words, at);
    }
    let Some(count) = number(&first[1..]).filter(|count| *count <= 1024) else {
        return Parsed::Wrong("a command has a number of words, at most 1024");
    };
    let mut words = Vec::with_capacity(count);
    for _ in 0..count {
        let Some((header, next)) = line(unread, at) else {
            return Parsed::More;
        };
        let Some(length) = header.strip_prefix(b"$").and_then(number).filter(|length| *length <= LONGEST) else {
            return Parsed::Wrong("a word is written $LENGTH, and is at most 1 MiB");
        };
        if unread.len() < next + length + 2 {
            return Parsed::More;
        }
        words.push(unread[next..next + length].to_vec());
        at = next + length + 2;
    }
    Parsed::Whole(words, at)
}

/// The line that starts at `from`, without its end, and where the next begins.
fn line(unread: &[u8], from: usize) -> Option<(&[u8], usize)> {
    let end = unread.get(from..)?.iter().position(|byte| *byte == b'\n')? + from;
    let text = &unread[from..end];
    Some((text.strip_suffix(b"\r").unwrap_or(text), end + 1))
}

fn number(digits: &[u8]) -> Option<usize> {
    std::str::from_utf8(digits).ok()?.parse().ok()
}

fn bulk(value: &[u8]) -> Vec<u8> {
    let mut out = format!("${}\r\n", value.len()).into_bytes();
    out.extend_from_slice(value);
    out.extend_from_slice(b"\r\n");
    out
}

fn many(values: &[&[u8]]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", values.len()).into_bytes();
    values.iter().for_each(|value| out.extend_from_slice(&bulk(value)));
    out
}

/// What a command is answered, and whether the client is leaving after it.
fn answer(keys: &mut Keys, log: &mut Option<File>, writable: bool, words: &[Vec<u8>]) -> (Vec<u8>, bool) {
    let name = String::from_utf8_lossy(&words[0]).to_ascii_uppercase();
    let rest = &words[1..];
    let wrong_count = || (format!("-ERR wrong number of arguments for '{}'\r\n", name.to_lowercase()).into_bytes(), false);
    let changes = matches!(name.as_str(), "SET" | "DEL" | "INCR" | "INCRBY" | "DECR" | "DECRBY");
    if changes && !writable {
        return (b"-ERR /data is read-only in this run: it was given with :ro\r\n".to_vec(), false);
    }
    // A key that counts: INCR and its kin add to it, by one or by what is said.
    let step = match (name.as_str(), rest) {
        ("INCR", [_]) => Some(1),
        ("DECR", [_]) => Some(-1),
        ("INCRBY", [_, by]) => std::str::from_utf8(by).ok().and_then(|by| by.parse::<i64>().ok()),
        ("DECRBY", [_, by]) => std::str::from_utf8(by).ok().and_then(|by| by.parse::<i64>().ok()).and_then(i64::checked_neg),
        _ => None,
    };
    let said = match (name.as_str(), rest) {
        ("PING", []) => b"+PONG\r\n".to_vec(),
        ("PING" | "ECHO", [text]) => bulk(text),
        ("GET", [key]) => keys.get(key).map_or(b"$-1\r\n".to_vec(), |value| bulk(value)),
        ("SET", [key, value]) => {
            keys.insert(key.clone(), value.clone());
            b"+OK\r\n".to_vec()
        }
        ("DEL", [_, ..]) => format!(":{}\r\n", rest.iter().filter(|key| keys.remove(*key).is_some()).count()).into_bytes(),
        ("EXISTS", [_, ..]) => format!(":{}\r\n", rest.iter().filter(|key| keys.contains_key(*key)).count()).into_bytes(),
        ("INCR" | "DECR", [key]) | ("INCRBY" | "DECRBY", [key, _]) => {
            let now = keys.get(key).map_or(Some(0i64), |value| std::str::from_utf8(value).ok()?.parse().ok());
            match now.zip(step).and_then(|(now, step)| now.checked_add(step)) {
                Some(next) => {
                    keys.insert(key.clone(), next.to_string().into_bytes());
                    format!(":{next}\r\n").into_bytes()
                }
                None => return (b"-ERR value is not an integer or out of range\r\n".to_vec(), false),
            }
        }
        // `KEYS *`, or `KEYS prefix*`: in order.
        ("KEYS", [pattern]) => match pattern.strip_suffix(b"*") {
            Some(prefix) if !prefix.contains(&b'*') => many(&keys.keys().filter(|key| key.starts_with(prefix)).map(Vec::as_slice).collect::<Vec<_>>()),
            _ => return (b"-ERR KEYS takes * or PREFIX* here\r\n".to_vec(), false),
        },
        ("DBSIZE", []) => format!(":{}\r\n", keys.len()).into_bytes(),
        // What a client says when it connects, before anyone asked it to:
        // which protocol (the older one is the one spoken here), its own
        // name, which database (there is one), and what commands there are.
        ("HELLO", []) | ("HELLO", [_]) if rest.first().is_none_or(|version| version.as_slice() == b"2") => many(&[b"server", b"kv-server", b"proto", b"2"]),
        ("HELLO", _) => return (b"-NOPROTO this server speaks protocol 2\r\n".to_vec(), false),
        ("CLIENT", _) => b"+OK\r\n".to_vec(),
        ("SELECT", [database]) if database.as_slice() == b"0" => b"+OK\r\n".to_vec(),
        ("SELECT", _) => return (b"-ERR there is one database, 0\r\n".to_vec(), false),
        ("COMMAND", _) => b"*0\r\n".to_vec(),
        ("QUIT", []) => return (b"+OK\r\n".to_vec(), true),
        ("PING" | "ECHO" | "GET" | "SET" | "DEL" | "EXISTS" | "INCR" | "DECR" | "INCRBY" | "DECRBY" | "KEYS" | "DBSIZE" | "QUIT", _) => return wrong_count(),
        _ => return (format!("-ERR unknown command '{}': this server has PING ECHO GET SET DEL EXISTS INCR DECR INCRBY DECRBY KEYS DBSIZE QUIT\r\n", name.escape_default()).into_bytes(), false),
    };
    // A change is in the file before it is answered.
    if changes {
        if let Some(file) = log {
            let written = many(&words.iter().map(Vec::as_slice).collect::<Vec<_>>());
            if let Err(why) = file.write_all(&written) {
                return (format!("-ERR the change is not kept: {why}\r\n").into_bytes(), false);
            }
        }
    }
    (said, false)
}

/// Reads the changes kept so far into `keys`, and opens the file to keep more
/// in: none when there is no /data, or when it was given read-only.
fn kept(keys: &mut Keys) -> std::io::Result<Option<File>> {
    if std::fs::metadata("/data").is_err() {
        return Ok(None);
    }
    let mut before = Vec::new();
    match File::open(LOG) {
        Ok(mut file) => {
            file.read_to_end(&mut before)?;
        }
        Err(why) if why.kind() == ErrorKind::NotFound => {}
        Err(why) => return Err(why),
    }
    let mut at = 0;
    let mut none: Option<File> = None;
    loop {
        match command(&before[at..]) {
            Parsed::Whole(words, used) => {
                if !words.is_empty() {
                    answer(keys, &mut none, true, &words);
                }
                at += used;
            }
            Parsed::More => break,
            Parsed::Wrong(_) => return Err(std::io::Error::other(format!("what is at byte {at} is not a change this server wrote; the file is left as it is"))),
        }
    }
    // A change that was cut short when the run was stopped is left out, and
    // the next change is written after the last whole one.
    match OpenOptions::new().create(true).write(true).open(LOG) {
        Ok(file) => {
            file.set_len(at as u64)?;
            let mut file = file;
            std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0))?;
            Ok(Some(file))
        }
        Err(_) => Ok(None),
    }
}
