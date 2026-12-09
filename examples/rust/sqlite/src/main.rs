// SPDX-License-Identifier: Apache-2.0

//! sqlite runs SQL against one SQLite database file.
//!
//! ```text
//! cargo build --release --target wasm32-wasip2      (with a wasi-sdk: see the README)
//! nautra run -i -v ./data:/data sqlite.wasm /data/tides.db < tides.sql
//! nautra run -v ./data:/data:ro sqlite.wasm /data/tides.db 'SELECT port, COUNT(*) FROM tides GROUP BY port'
//! ```
//!
//! SQLite itself is inside the program: the C source the `rusqlite` crate
//! carries, compiled for WASI. The file it writes is an ordinary SQLite
//! database, the same one `sqlite3` opens on the host.

use std::io::Read;
use std::process::ExitCode;
use std::time::Duration;

use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::types::ValueRef;
use rusqlite::{Batch, Connection, ErrorCode, OpenFlags};

fn main() -> ExitCode {
    let mut words = std::env::args().skip(1);
    let Some(file) = words.next() else {
        eprintln!("usage: sqlite FILE 'STATEMENT'...    or statements on stdin, with -i");
        return ExitCode::FAILURE;
    };
    let mut statements: Vec<String> = words.collect();
    if statements.is_empty() {
        // Statements on stdin, which a run reads only with -i.
        let mut text = String::new();
        let _ = std::io::stdin().read_to_string(&mut text);
        if text.trim().is_empty() {
            eprintln!("usage: sqlite FILE 'STATEMENT'...    or statements on stdin, with -i");
            return ExitCode::FAILURE;
        }
        statements.push(text);
    }

    let db = match open(&file) {
        Ok(db) => db,
        Err(why) if locked(&why) => {
            eprintln!("sqlite: {file}: {why}: another run holds {file}.lock, or one that was stopped left it behind");
            return ExitCode::FAILURE;
        }
        Err(why) => {
            eprintln!("sqlite: {file}: {why}: is its directory on the run line? -v DIR:/data, or -v DIR:/data:ro to only read");
            return ExitCode::FAILURE;
        }
    };
    for text in &statements {
        if let Err(why) = run(&db, text) {
            eprintln!("sqlite: {why}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn locked(why: &rusqlite::Error) -> bool {
    matches!(why.sqlite_error_code(), Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked))
}

/// The database to read and write, made if it is not there; or, where the
/// directory was given read-only, the database as it stands.
///
/// Built for WASI, SQLite locks a database by making the directory
/// `FILE.lock` beside it. On a read-only mount it cannot, and refuses the
/// first query (*access permission denied*). `immutable` tells it that
/// nothing can change the file, so it takes no lock.
fn open(file: &str) -> rusqlite::Result<Connection> {
    let written = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE)
        // Another run using the same file holds its lock for a moment.
        .and_then(|db| db.busy_timeout(Duration::from_secs(5)).map(|_| db))
        .and_then(|db| db.execute_batch("PRAGMA user_version").map(|_| db));
    match written {
        Ok(db) => Ok(db),
        // Locked by another run, or not there to read at all: say so.
        Err(why) if locked(&why) => Err(why),
        Err(why) if std::fs::metadata(file).is_err() => Err(why),
        Err(_) => {
            let uri = format!("file:{}?immutable=1", file.replace('%', "%25").replace('?', "%3f").replace('#', "%23"));
            Connection::open_with_flags(uri, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI)
        }
    }
}

/// Every statement of one text, in order: a statement with columns prints
/// its rows, one that changed rows says how many.
fn run(db: &Connection, text: &str) -> rusqlite::Result<()> {
    let mut batch = Batch::new(db, text);
    while let Some(mut statement) = batch.next()? {
        let labels: Vec<String> = statement.column_names().map(String::from).collect();
        let before = db.total_changes();
        let mut found = statement.query([])?;
        let mut rows: Vec<Vec<String>> = Vec::new();
        while let Some(row) = found.next()? {
            rows.push((0..labels.len()).map(|column| row.get_ref(column).map(shown)).collect::<rusqlite::Result<_>>()?);
        }
        let changed = db.total_changes() - before;
        if !labels.is_empty() {
            table(&labels, &rows);
        } else if changed > 0 {
            println!("changed {changed}");
        }
    }
    Ok(())
}

fn shown(value: ValueRef<'_>) -> String {
    match value {
        ValueRef::Null => String::new(),
        ValueRef::Integer(number) => number.to_string(),
        ValueRef::Real(number) => number.to_string(),
        ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
        ValueRef::Blob(bytes) => format!("<{} bytes>", bytes.len()),
    }
}

/// Columns as wide as their widest value, two spaces apart.
fn table(labels: &[String], rows: &[Vec<String>]) {
    let width = |column: usize| {
        rows.iter()
            .map(|row| row.get(column).map_or(0, |cell| cell.chars().count()))
            .chain([labels[column].chars().count()])
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..labels.len()).map(width).collect();
    let line = |cells: &[String]| {
        let cells: Vec<String> = cells.iter().zip(&widths).map(|(cell, width)| format!("{cell:<width$}")).collect();
        println!("{}", cells.join("  ").trim_end());
    };
    line(labels);
    rows.iter().for_each(|row| line(row));
}
