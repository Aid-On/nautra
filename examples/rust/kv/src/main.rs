// SPDX-License-Identifier: Apache-2.0

//! kv keeps keys and values in an embedded database, one file under /data.
//!
//! ```text
//! cargo build --release --target wasm32-wasip2
//! nautra run -v ./data:/data kv.wasm set port Hakodate
//! nautra run -v ./data:/data:ro kv.wasm get port
//! ```
//!
//! The database is [redb](https://www.redb.org): transactions, and a file
//! that survives a run that is killed half way. There is no server to grant
//! a port to. The whole database is one directory on the run line, and a
//! run that only reads is given it read-only.

use std::process::ExitCode;

use redb::{Database, ReadOnlyDatabase, ReadableDatabase, ReadableTable, TableDefinition, TableError};

const FILE: &str = "/data/kv.redb";
const PAIRS: TableDefinition<&str, &str> = TableDefinition::new("pairs");

type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("kv: {why}");
            ExitCode::FAILURE
        }
    }
}

/// Whether what was asked for was there.
fn run(words: &[&str]) -> Result<bool, Failure> {
    match words {
        ["set", key, value] => {
            let change = writing()?.begin_write()?;
            change.open_table(PAIRS)?.insert(*key, *value)?;
            change.commit()?;
            Ok(true)
        }
        ["del", key] => {
            let change = writing()?.begin_write()?;
            let was = change.open_table(PAIRS)?.remove(*key)?.is_some();
            change.commit()?;
            Ok(was)
        }
        ["get", key] => {
            let Some(pairs) = reading()? else { return Ok(false) };
            let found = pairs.get(*key)?.map(|value| value.value().to_string());
            if let Some(value) = &found {
                println!("{value}");
            }
            Ok(found.is_some())
        }
        ["list"] | ["list", _] => {
            let prefix = words.get(1).copied().unwrap_or("");
            let Some(pairs) = reading()? else { return Ok(true) };
            for pair in pairs.range(prefix..)? {
                let (key, value) = pair?;
                if !key.value().starts_with(prefix) {
                    break;
                }
                println!("{}\t{}", key.value(), value.value());
            }
            Ok(true)
        }
        _ => Err("usage: kv set KEY VALUE | get KEY | del KEY | list [PREFIX]".into()),
    }
}

/// The database opened to change it, made if it is not there yet.
fn writing() -> Result<Database, Failure> {
    Database::create(FILE).map_err(|why| format!("{FILE} cannot be opened to write ({why}): run with -v DIR:/data, not read-only").into())
}

/// The pairs as they are now, or none when nothing was ever set. Opened
/// without asking to write, so a read-only mount is enough.
fn reading() -> Result<Option<redb::ReadOnlyTable<&'static str, &'static str>>, Failure> {
    if std::fs::metadata("/data").is_err() {
        return Err(format!("{FILE} cannot be read: run with -v DIR:/data").into());
    }
    if std::fs::metadata(FILE).is_err() {
        return Ok(None);
    }
    let database = ReadOnlyDatabase::open(FILE)?;
    match database.begin_read()?.open_table(PAIRS) {
        Ok(pairs) => Ok(Some(pairs)),
        Err(TableError::TableDoesNotExist(_)) => Ok(None),
        Err(why) => Err(why.into()),
    }
}
