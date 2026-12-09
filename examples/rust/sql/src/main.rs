// SPDX-License-Identifier: Apache-2.0

//! sql runs SQL over the CSV files of one directory: each `NAME.csv` under
//! /data is the table `NAME`.
//!
//! ```text
//! cargo build --release --target wasm32-wasip2
//! nautra run -v ./data:/data:ro sql.wasm 'SELECT port, COUNT(*) AS days FROM tides GROUP BY port'
//! nautra run -i -v ./data:/data sql.wasm < changes.sql
//! ```
//!
//! The engine is [GlueSQL](https://gluesql.org), which is Rust all the way
//! down, so it builds for WASI with nothing but cargo. There is no database
//! server and no port: the data is a directory on the run line, read-only
//! for a run that only asks.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use gluesql::prelude::{CsvStorage, Glue, Payload, Value};

fn main() -> ExitCode {
    let mut statements: Vec<String> = std::env::args().skip(1).collect();
    if statements.is_empty() {
        // Statements on stdin, which a run reads only with -i.
        let mut text = String::new();
        let _ = std::io::stdin().read_to_string(&mut text);
        if text.trim().is_empty() {
            eprintln!("usage: sql 'STATEMENT'...    or statements on stdin, with -i");
            return ExitCode::FAILURE;
        }
        statements.push(text);
    }

    if std::fs::metadata("/data").is_err() {
        eprintln!("sql: there is no /data: run with -v DIR:/data, or -v DIR:/data:ro to only read");
        return ExitCode::FAILURE;
    }
    // Not CsvStorage::new, which makes the directory first: on a read-only
    // mount that is refused even though the directory is there.
    let mut glue = Glue::new(CsvStorage { path: PathBuf::from("/data") });
    for statement in &statements {
        match glue.execute(statement) {
            Ok(answers) => answers.iter().for_each(show),
            Err(why) => {
                eprintln!("sql: {why}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn show(answer: &Payload) {
    match answer {
        Payload::Select { labels, rows } => {
            let rows: Vec<Vec<String>> = rows.iter().map(|row| row.iter().map(text).collect()).collect();
            table(labels, &rows);
        }
        // A table with no schema answers `SELECT *` with a map for each row.
        Payload::SelectMap(found) => {
            let found: Vec<BTreeMap<&String, &Value>> = found.iter().map(|row| row.iter().collect()).collect();
            let mut labels: Vec<String> = found.iter().flat_map(|row| row.keys().map(|key| key.to_string())).collect();
            labels.sort();
            labels.dedup();
            let rows: Vec<Vec<String>> = found
                .iter()
                .map(|row| labels.iter().map(|label| row.get(label).map(|value| text(value)).unwrap_or_default()).collect())
                .collect();
            table(&labels, &rows);
        }
        Payload::Insert(count) => println!("inserted {count}"),
        Payload::Update(count) => println!("updated {count}"),
        Payload::Delete(count) => println!("deleted {count}"),
        Payload::Create => println!("created"),
        Payload::DropTable(count) => println!("dropped {count}"),
        other => println!("{other:?}"),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        other => String::from(other),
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
