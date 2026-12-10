// SPDX-License-Identifier: Apache-2.0

//! duckdb runs SQL in DuckDB: over the files of a directory, and in a
//! database file or in memory.
//!
//! ```text
//! cargo build --release --target wasm32-wasip2      (with a wasi-sdk: see the README)
//! nautra run -v ./data:/data:ro duckdb.wasm :memory: "SELECT port, COUNT(*) FROM '/data/tides.csv' GROUP BY port"
//! nautra run -v ./data:/data duckdb.wasm /data/tides.duckdb "CREATE TABLE tides AS FROM '/data/tides.csv'"
//! ```
//!
//! DuckDB itself is inside the program: the C++ source the `duckdb` crate
//! carries, compiled for WASI with exceptions and one thread.

use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use duckdb::arrow::record_batch::RecordBatch;
use duckdb::arrow::util::display::{ArrayFormatter, FormatOptions};
use duckdb::{AccessMode, Config, Connection};

fn main() -> ExitCode {
    let mut words = std::env::args().skip(1);
    let Some(file) = words.next() else {
        eprintln!("usage: duckdb FILE|:memory: 'STATEMENT'...    or statements on stdin, with -i");
        return ExitCode::FAILURE;
    };
    let mut statements: Vec<String> = words.collect();
    if statements.is_empty() {
        // Statements on stdin, which a run reads only with -i.
        let mut text = String::new();
        let _ = std::io::stdin().read_to_string(&mut text);
        statements = split(&text);
        if statements.is_empty() {
            eprintln!("usage: duckdb FILE|:memory: 'STATEMENT'...    or statements on stdin, with -i");
            return ExitCode::FAILURE;
        }
    }

    let (db, held) = match open(&file) {
        Ok(opened) => opened,
        Err(why) => {
            eprintln!("duckdb: {file}: {why}");
            return ExitCode::FAILURE;
        }
    };
    let mut code = ExitCode::SUCCESS;
    for statement in &statements {
        if let Err(why) = run(&db, statement) {
            eprintln!("duckdb: {why}");
            code = ExitCode::FAILURE;
            break;
        }
    }
    // The file is closed before the lock on it is let go.
    drop(db);
    drop(held);
    code
}

/// WASI has no file locks, and what DuckDB asks for in their place is only
/// said to be held (wasi/missing.c). So this program keeps two runs from one
/// database file itself: the directory `FILE.lock`, made before the file is
/// opened to write and removed when the run is done. Making a directory
/// either succeeds or finds it there, whoever else tries at that moment.
struct Held(PathBuf);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// How long a run waits for another to be done with the file.
const WAIT: Duration = Duration::from_secs(5);

/// The database in memory; or the file to read and write, made if it is not
/// there, with its lock; or, where the directory was given read-only, the
/// file as it stands, with none.
fn open(file: &str) -> Result<(Connection, Option<Held>), String> {
    // An extension is neither fetched nor loaded: a run has no network to
    // fetch one with unless it is granted, and this build loads no code once
    // it runs. Parquet and JSON are linked in (Cargo.toml).
    let config = || Config::default().enable_autoload_extension(false)?.with("autoinstall_known_extensions", "false");
    let said = |why: duckdb::Error| why.to_string();
    if file == ":memory:" {
        return Ok((Connection::open_in_memory_with_flags(config().map_err(said)?).map_err(said)?, None));
    }

    let lock = PathBuf::from(format!("{file}.lock"));
    let began = Instant::now();
    loop {
        match std::fs::create_dir(&lock) {
            Ok(()) => {
                let held = Held(lock);
                let db = Connection::open_with_flags(file, config().map_err(said)?).map_err(said)?;
                return Ok((db, Some(held)));
            }
            Err(why) if why.kind() == ErrorKind::AlreadyExists => {
                if began.elapsed() >= WAIT {
                    return Err(format!("database is locked: another run holds {}, or one that was stopped left it behind", lock.display()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            // The directory cannot be written, or is not there at all.
            Err(_) if std::fs::metadata(file).is_ok() => {
                let config = config().and_then(|config| config.access_mode(AccessMode::ReadOnly)).map_err(said)?;
                return Ok((Connection::open_with_flags(file, config).map_err(said)?, None));
            }
            Err(why) => return Err(format!("{why}: is its directory on the run line? -v DIR:/data to make a database, or -v DIR:/data:ro to read one")),
        }
    }
}

/// One statement: its rows if it has any.
fn run(db: &Connection, statement: &str) -> duckdb::Result<()> {
    let mut prepared = db.prepare(statement)?;
    let batches: Vec<RecordBatch> = prepared.query_arrow([])?.collect();
    let Some(first) = batches.first() else {
        return Ok(());
    };
    let labels: Vec<String> = first.schema().fields().iter().map(|field| field.name().clone()).collect();
    let options = FormatOptions::default();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for batch in &batches {
        let columns: Vec<ArrayFormatter<'_>> = batch
            .columns()
            .iter()
            .map(|column| ArrayFormatter::try_new(column.as_ref(), &options))
            .collect::<Result<_, _>>()
            .map_err(|why| duckdb::Error::ToSqlConversionFailure(Box::new(why)))?;
        rows.extend((0..batch.num_rows()).map(|row| columns.iter().map(|column| column.value(row).to_string()).collect()));
    }
    table(&labels, &rows);
    Ok(())
}

/// The statements of a text: split at each `;` that is not inside quotes or
/// after `--`.
fn split(text: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut statement = String::new();
    let mut quote: Option<char> = None;
    let mut comment = false;
    let mut before = ' ';
    for letter in text.chars() {
        if comment {
            comment = letter != '\n';
        } else if let Some(open) = quote {
            if letter == open {
                quote = None;
            }
        } else if letter == '\'' || letter == '"' {
            quote = Some(letter);
        } else if letter == '-' && before == '-' {
            comment = true;
        }
        if letter == ';' && quote.is_none() && !comment {
            statements.push(std::mem::take(&mut statement));
        } else {
            statement.push(letter);
        }
        before = letter;
    }
    statements.push(statement);
    statements.into_iter().map(|one| one.trim().to_string()).filter(|one| !one.is_empty() && !one.lines().all(|line| line.trim().is_empty() || line.trim().starts_with("--"))).collect()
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
