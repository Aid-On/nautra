// SPDX-License-Identifier: Apache-2.0

//! reach says what it can reach. It lists its environment, then tries each
//! thing it is given: a path is listed or read, a HOST:PORT is connected to.
//!
//! ```text
//! cargo build --release --target wasm32-wasip2
//! nautra run reach.wasm / /etc/passwd example.com:80
//! ```
//!
//! Run it with nothing granted and every line says "refused". Each grant on
//! the run line turns exactly one of them around.

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

fn main() {
    let asked: Vec<String> = env::args().skip(1).collect();
    let asked = if asked.is_empty() {
        vec!["/".to_string(), "/etc/passwd".to_string(), "example.com:80".to_string()]
    } else {
        asked
    };

    let mut variables: Vec<String> = env::vars().map(|(name, _)| name).collect();
    variables.sort();
    say("environment", &if variables.is_empty() { "empty".to_string() } else { variables.join(" ") });

    for thing in &asked {
        let found = if thing.starts_with('/') || thing.starts_with('.') { path(thing) } else { network(thing) };
        say(thing, &found);
    }
}

fn say(what: &str, found: &str) {
    println!("{what:<20} {found}");
}

/// A directory is listed, a file is read.
fn path(at: &str) -> String {
    match fs::read_dir(at) {
        Ok(entries) => {
            let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            let written = match fs::write(format!("{at}/.reach"), b"reach was here\n") {
                Ok(()) => {
                    let _ = fs::remove_file(format!("{at}/.reach"));
                    "writable"
                }
                Err(_) => "read-only",
            };
            format!("a directory, {written}: {}", if names.is_empty() { "empty".to_string() } else { names.join(" ") })
        }
        Err(_) => match fs::read(at) {
            Ok(bytes) => format!("a file of {} bytes", bytes.len()),
            Err(why) => format!("refused ({why})"),
        },
    }
}

/// HOST:PORT is connected to and asked for its first line over HTTP.
fn network(to: &str) -> String {
    let addresses = match to.to_socket_addrs() {
        Ok(addresses) => addresses.collect::<Vec<_>>(),
        Err(why) => return format!("refused ({why})"),
    };
    let mut last = "no address".to_string();
    for address in addresses {
        match TcpStream::connect_timeout(&address, Duration::from_secs(5)) {
            Ok(mut stream) => {
                let host = to.rsplit_once(':').map(|(host, _)| host).unwrap_or(to);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = write!(stream, "HEAD / HTTP/1.0\r\nHost: {host}\r\n\r\n");
                let mut reply = [0u8; 64];
                let read = stream.read(&mut reply).unwrap_or(0);
                let line = String::from_utf8_lossy(&reply[..read]);
                let line = line.lines().next().unwrap_or("").trim().to_string();
                return format!("connected to {address}{}", if line.is_empty() { String::new() } else { format!(": {line}") });
            }
            Err(why) => last = format!("refused ({why})"),
        }
    }
    last
}
