// SPDX-License-Identifier: Apache-2.0

//! notes-api is an HTTP service that keeps its notes in one directory.
//!
//! ```text
//! cargo build --release --target wasm32-wasip2
//! nautra run -p 8080:80 -v ./data:/data notes_api.wasm
//!
//! curl -d 'high water at 04:12' http://127.0.0.1:8080/notes
//! curl http://127.0.0.1:8080/notes
//! ```
//!
//! The service opens no port: it exports a handler, and nautra listens for
//! it. Everything it keeps is in /data, which is the one directory the run
//! line gives it.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};

use wasi::http::types::{Fields, IncomingRequest, Method, OutgoingBody, OutgoingResponse, ResponseOutparam};

const NOTES: &str = "/data/notes.txt";
/// The longest note taken, in bytes.
const LONGEST: usize = 4096;

struct Service;

impl wasi::exports::http::incoming_handler::Guest for Service {
    fn handle(request: IncomingRequest, out: ResponseOutparam) {
        let target = request.path_with_query().unwrap_or_default();
        let path = target.split('?').next().unwrap_or("");
        let (status, text) = match (request.method(), path) {
            (Method::Get, "/") => (200, "GET /notes lists the notes; POST /notes adds the request body as one\n".to_string()),
            (Method::Get, "/notes") => list(),
            (Method::Post, "/notes") => add(&request),
            (_, "/") | (_, "/notes") => (405, "GET or POST\n".to_string()),
            _ => (404, format!("nothing at {path}\n")),
        };
        answer(out, status, &text);
    }
}

fn list() -> (u16, String) {
    match fs::read_to_string(NOTES) {
        Ok(notes) => (200, notes),
        Err(why) if why.kind() == ErrorKind::NotFound && fs::metadata("/data").is_ok() => (200, String::new()),
        Err(why) => (500, format!("the notes cannot be read ({why}): run the service with -v DIR:/data\n")),
    }
}

fn add(request: &IncomingRequest) -> (u16, String) {
    let note = match body(request) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).split_whitespace().collect::<Vec<_>>().join(" "),
        Err(why) => return (413, format!("{why}\n")),
    };
    if note.is_empty() {
        return (400, "the note is empty: send it as the request body\n".to_string());
    }
    let written = OpenOptions::new()
        .append(true)
        .create(true)
        .open(NOTES)
        .and_then(|mut notes| writeln!(notes, "{note}"));
    match written {
        Ok(()) => {
            let count = fs::read_to_string(NOTES).map(|notes| notes.lines().count()).unwrap_or(0);
            (201, format!("noted; {count} in all\n"))
        }
        Err(why) => (500, format!("the note cannot be kept ({why}): run the service with -v DIR:/data, not read-only\n")),
    }
}

/// The request body, refused once it is longer than a note may be.
fn body(request: &IncomingRequest) -> Result<Vec<u8>, String> {
    let incoming = request.consume().map_err(|_| "the request has no body".to_string())?;
    let stream = incoming.stream().map_err(|_| "the request has no body".to_string())?;
    let mut bytes = Vec::new();
    // A read ends with an error when the body has ended.
    while let Ok(more) = stream.blocking_read(LONGEST as u64) {
        bytes.extend_from_slice(&more);
        if bytes.len() > LONGEST {
            return Err(format!("a note is at most {LONGEST} bytes"));
        }
    }
    Ok(bytes)
}

fn answer(out: ResponseOutparam, status: u16, text: &str) {
    let headers = Fields::new();
    let _ = headers.set("content-type", &[b"text/plain; charset=utf-8".to_vec()]);
    let response = OutgoingResponse::new(headers);
    let _ = response.set_status_code(status);
    let body = response.body().expect("a new response has a body");
    ResponseOutparam::set(out, Ok(response));
    {
        let stream = body.write().expect("a new body has a stream");
        // One write takes at most 4096 bytes.
        for part in text.as_bytes().chunks(4096) {
            if stream.blocking_write_and_flush(part).is_err() {
                break;
            }
        }
    }
    let _ = OutgoingBody::finish(body, None);
}

wasi::http::proxy::export!(Service);
