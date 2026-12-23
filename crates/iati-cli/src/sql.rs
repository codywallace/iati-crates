// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Write the statements that put a dataset in front of a SQL engine.
//!
//! A script names the exact files of one export, taken from one reading of the
//! manifest. An engine that runs it therefore sees one consistent generation: it
//! can neither miss a file nor count a publication twice while another export is
//! under way. Run the script again after the next export.
//!
//! For DuckDB the script defines one view for each table over its Parquet files.
//! Nothing is imported. For PostgreSQL it replaces one table for each dataset
//! table inside a single transaction, loading the rows through `iati rows`.
use crate::{Error, Result, dataset::Active};
pub use iati::transform::request::Dialect;
use iati::{
    arrow::{
        arrow_schema::{DataType, SchemaRef},
        relational::Tables,
        view::Table,
    },
    transform::request::Request,
};
use std::path::Path;

/// What to write.
#[derive(Clone, Debug)]
pub struct Script {
    pub dialect: Dialect,
    /// The schema that holds the views or tables. DuckDB uses its current schema
    /// when none is given. PostgreSQL uses `iati`.
    pub schema: Option<String>,
    /// PostgreSQL only: add the primary key of each table after loading it.
    pub keys: bool,
    /// The command that PostgreSQL's client runs to read the rows. The default
    /// is this executable.
    pub program: Option<String>,
    /// Also ask this question of the tables.
    pub totals: Option<Request>,
}
impl Script {
    pub fn new(dialect: Dialect) -> Self {
        Self {
            dialect,
            schema: None,
            keys: false,
            program: None,
            totals: None,
        }
    }
}

/// The Arrow schema of a dataset table by its name.
pub fn schema(table: &str) -> Result<SchemaRef> {
    if let Some(table) = Table::ALL.into_iter().find(|t| t.name() == table) {
        return Ok(table.schema());
    }
    let position = ["nodes", "fields", "money"]
        .iter()
        .position(|name| *name == table)
        .ok_or_else(|| Error::Usage(format!("{table:?} is not a dataset table")))?;
    let schemas = Tables::schemas()
        .map_err(|e| Error::io(format!("schema of {table}"))(std::io::Error::other(e)))?;
    Ok(schemas[position].clone())
}

/// The columns to index a table by, and whether they can be a primary key.
///
/// An analyst table has a documented key. It is a primary key when none of its
/// columns is optional: an activity-level allocation has no transaction ordinal,
/// so that table gets an index. A full-model table is indexed by its record.
pub fn key(table: &str) -> Result<(&'static [&'static str], bool)> {
    let Some(analyst) = Table::ALL.into_iter().find(|t| t.name() == table) else {
        schema(table)?;
        return Ok((&["snapshot", "dataset", "record_ordinal"], false));
    };
    let primary = analyst.key().iter().all(|name| {
        analyst
            .columns()
            .iter()
            .any(|column| column.name == *name && !column.nullable)
    });
    Ok((analyst.key(), primary))
}

/// The engine's name for a column type.
fn column_type(dialect: Dialect, kind: &DataType) -> Option<String> {
    Some(match (kind, dialect) {
        (DataType::Utf8 | DataType::LargeUtf8, Dialect::DuckDb) => "VARCHAR".to_owned(),
        (DataType::Utf8 | DataType::LargeUtf8, Dialect::Postgres) => "text".to_owned(),
        (DataType::UInt64, Dialect::DuckDb) => "UBIGINT".to_owned(),
        // PostgreSQL has no unsigned type. Ordinals count the records and rows of
        // one file, far below the 63 bits a bigint holds. A larger value would
        // fail the load: it cannot be stored wrongly.
        (DataType::UInt64, Dialect::Postgres) => "bigint".to_owned(),
        (DataType::Date32, Dialect::DuckDb) => "DATE".to_owned(),
        (DataType::Date32, Dialect::Postgres) => "date".to_owned(),
        (DataType::Decimal128(precision, scale), Dialect::DuckDb) => {
            format!("DECIMAL({precision},{scale})")
        }
        (DataType::Decimal128(precision, scale), Dialect::Postgres) => {
            format!("numeric({precision},{scale})")
        }
        (DataType::Boolean, Dialect::DuckDb) => "BOOLEAN".to_owned(),
        (DataType::Boolean, Dialect::Postgres) => "boolean".to_owned(),
        _ => return None,
    })
}

/// A text literal. Both engines read a doubled quote as one quote and treat a
/// backslash as an ordinary character under their default settings.
fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
/// A quoted identifier.
fn identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
/// A path as SQL text. DuckDB reads forward slashes on every platform.
fn path_text(path: &Path) -> Result<String> {
    let text = path.to_str().ok_or_else(|| {
        Error::Usage(format!(
            "{} is not Unicode text and cannot be written in a script",
            path.display()
        ))
    })?;
    if text.contains(['\n', '\r', '\0']) {
        return Err(Error::Usage(format!(
            "{} holds a line break and cannot be written in a script",
            path.display()
        )));
    }
    Ok(if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.to_owned()
    })
}

/// A schema name that needs no thought about quoting anywhere it is used.
fn schema_name(name: &str) -> Result<&str> {
    let mut letters = name.chars();
    let plain = letters
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && letters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && name.len() <= 63;
    if plain {
        Ok(name)
    } else {
        Err(Error::Usage(format!(
            "--schema {name:?} must start with a lowercase letter or an underscore and hold \
             only lowercase letters, digits and underscores, at most 63 of them"
        )))
    }
}

fn qualified(schema: Option<&str>, table: &str) -> String {
    match schema {
        Some(schema) => format!("{}.{}", identifier(schema), identifier(table)),
        None => identifier(table),
    }
}

fn preamble(active: &Active, purpose: &str, text: &mut String) {
    let manifest = &active.manifest;
    text.push_str(&format!("-- {purpose}\n"));
    text.push_str(&format!(
        "-- dataset   {}\n",
        active.root.display().to_string().replace(['\n', '\r'], " ")
    ));
    text.push_str(&format!("-- manifest  sha256 {}\n", active.sha256));
    text.push_str(&format!(
        "-- written   by {} {} ({}), codes {}\n",
        manifest.generator.name,
        manifest.generator.version,
        manifest.generator.build,
        manifest.settings.codes
    ));
    if !manifest.complete {
        let summary = &manifest.summary;
        text.push_str(&format!(
            "-- INCOMPLETE: {} stale and {} rejected publications, {} omitted records. \
             Totals leave them out.\n",
            summary.stale, summary.rejected, summary.omitted_records
        ));
    }
    text.push_str(
        "-- The statements name the files of this one export. Write the script again after \
         the next export.\n",
    );
}

fn duckdb(active: &Active, script: &Script, text: &mut String) -> Result<()> {
    let schema = script.schema.as_deref().map(schema_name).transpose()?;
    preamble(
        active,
        "DuckDB views over an iati export. Nothing is imported: each view reads the Parquet files in place.",
        text,
    );
    text.push_str("BEGIN TRANSACTION;\n");
    if let Some(schema) = schema {
        text.push_str(&format!(
            "CREATE SCHEMA IF NOT EXISTS {};\n",
            identifier(schema)
        ));
    }
    for table in active.tables() {
        let files = active.files(table)?;
        let name = qualified(schema, table);
        if files.is_empty() {
            // A table without rows has no files. The view still has its columns.
            let columns = self::schema(table)?
                .fields()
                .iter()
                .map(|column| {
                    column_type(Dialect::DuckDb, column.data_type())
                        .map(|kind| {
                            format!("CAST(NULL AS {kind}) AS {}", identifier(column.name()))
                        })
                        .ok_or_else(|| untyped(table, column.name()))
                })
                .collect::<Result<Vec<_>>>()?;
            text.push_str(&format!(
                "CREATE OR REPLACE VIEW {name} AS SELECT {} WHERE false;\n",
                columns.join(", ")
            ));
            continue;
        }
        text.push_str(&format!(
            "CREATE OR REPLACE VIEW {name} AS SELECT * FROM read_parquet([\n"
        ));
        for (i, path) in files.iter().enumerate() {
            let end = if i + 1 == files.len() { "" } else { "," };
            text.push_str(&format!("  {}{end}\n", literal(&path_text(path)?)));
        }
        text.push_str("]);\n");
    }
    text.push_str("COMMIT;\n");
    if let Some(request) = &script.totals {
        if let Some(schema) = schema {
            text.push_str(&format!("USE {};\n", identifier(schema)));
        }
        text.push_str(&request.sql(Dialect::DuckDb));
        text.push('\n');
    }
    Ok(())
}

fn untyped(table: &str, column: &str) -> Error {
    Error::Usage(format!(
        "column {column} of {table} has a type this command cannot name in SQL"
    ))
}

/// A word for the shell that runs the loader. PostgreSQL's client hands the
/// command line to `sh` on Unix and to `cmd` on Windows.
fn shell_word(word: &str) -> Result<String> {
    let refused = |why: &str| {
        Err(Error::Usage(format!(
            "{word:?} holds {why} and cannot be written in a loader command"
        )))
    };
    if word.contains(['\n', '\r', '\0']) {
        return refused("a line break");
    }
    if cfg!(windows) {
        // Inside double quotes cmd still expands %NAME% and reads a quote as the end.
        if word.contains(['"', '%']) {
            return refused("a quote or a percent sign");
        }
        Ok(format!("\"{word}\""))
    } else {
        Ok(format!("'{}'", word.replace('\'', "'\\''")))
    }
}

fn postgres(active: &Active, script: &Script, text: &mut String) -> Result<()> {
    let schema = schema_name(script.schema.as_deref().unwrap_or("iati"))?;
    let program = match &script.program {
        Some(program) => program.clone(),
        None => std::env::current_exe()
            .ok()
            .and_then(|path| path.to_str().map(str::to_owned))
            .unwrap_or_else(|| "iati".to_owned()),
    };
    let root = active.root.to_str().ok_or_else(|| {
        Error::Usage(format!(
            "{} is not Unicode text and cannot be written in a script",
            active.root.display()
        ))
    })?;
    preamble(
        active,
        "Load an iati export into PostgreSQL. Run it with psql on the machine that holds the dataset.",
        text,
    );
    text.push_str(
        "-- The load is one transaction. Other sessions see the previous tables until it \
         commits,\n-- and nothing changes when any step fails.\n",
    );
    text.push_str("\\set ON_ERROR_STOP on\nBEGIN;\n");
    // A first load has nothing to drop, and saying so for each table is noise.
    text.push_str("SET LOCAL client_min_messages = warning;\n");
    text.push_str(&format!(
        "CREATE SCHEMA IF NOT EXISTS {};\n",
        identifier(schema)
    ));
    // A table of the same name that this command did not load is somebody's data.
    let names: Vec<String> = active.tables().map(literal).collect();
    text.push_str(&format!(
        "DO $iati$\nDECLARE\n  found text;\nBEGIN\n  FOREACH found IN ARRAY ARRAY[{}] LOOP\n    \
         IF to_regclass(format('%I.%I', {schema_text}, found)) IS NOT NULL\n       AND \
         coalesce(obj_description(to_regclass(format('%I.%I', {schema_text}, found)), \
         'pg_class'), '') NOT LIKE 'iati-dataset/%' THEN\n      RAISE EXCEPTION 'table %.% was \
         not loaded by iati sql. Choose another schema with --schema', {schema_text}, found;\n    \
         END IF;\n  END LOOP;\nEND\n$iati$;\n",
        names.join(", "),
        schema_text = literal(schema),
    ));
    for table in active.tables() {
        let name = qualified(Some(schema), table);
        let listing = &active.manifest.tables[table];
        let columns = self::schema(table)?
            .fields()
            .iter()
            .map(|column| {
                let kind = column_type(Dialect::Postgres, column.data_type())
                    .ok_or_else(|| untyped(table, column.name()))?;
                let required = if column.is_nullable() {
                    ""
                } else {
                    " NOT NULL"
                };
                Ok(format!("  {} {kind}{required}", identifier(column.name())))
            })
            .collect::<Result<Vec<_>>>()?;
        text.push_str(&format!("DROP TABLE IF EXISTS {name};\n"));
        text.push_str(&format!(
            "CREATE TABLE {name} (\n{}\n);\n",
            columns.join(",\n")
        ));
        text.push_str(&format!(
            "COMMENT ON TABLE {name} IS {};\n",
            literal(&format!(
                "{} {} manifest {}",
                active.manifest.format, listing.schema, active.sha256
            ))
        ));
        if !listing.files.is_empty() {
            let command = format!(
                "{} rows {} {table} --pin {}",
                shell_word(&program)?,
                shell_word(root)?,
                active.sha256
            );
            text.push_str(&format!(
                "\\copy {name} FROM PROGRAM {} WITH (FORMAT csv, HEADER true)\n",
                literal(&command)
            ));
        }
        if script.keys {
            let (key, primary) = key(table)?;
            let columns: Vec<String> = key.iter().map(|column| identifier(column)).collect();
            let columns = columns.join(", ");
            text.push_str(&if primary {
                format!("ALTER TABLE {name} ADD PRIMARY KEY ({columns});\n")
            } else {
                format!("CREATE INDEX ON {name} ({columns});\n")
            });
        }
    }
    text.push_str("COMMIT;\n");
    text.push_str(&format!(
        "ANALYZE {};\n",
        active
            .tables()
            .map(|table| qualified(Some(schema), table))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    if let Some(request) = &script.totals {
        text.push_str(&format!("SET search_path TO {};\n", identifier(schema)));
        text.push_str(&request.sql(Dialect::Postgres));
        text.push('\n');
    }
    Ok(())
}

/// The script for one engine over one reading of the manifest.
pub fn script(active: &Active, script: &Script) -> Result<String> {
    if let Some(request) = &script.totals {
        let valuation = active.manifest.settings.valuation.as_ref();
        match (&request.target, valuation) {
            (Some(target), Some(valuation)) if *target == valuation.target => {}
            (Some(target), Some(valuation)) => {
                return Err(Error::Usage(format!(
                    "{} holds amounts converted to {}, not {target}. Export it again with \
                     --to {target}",
                    active.root.display(),
                    valuation.target
                )));
            }
            (Some(target), None) => {
                return Err(Error::Usage(format!(
                    "{} was exported without rates and holds no converted amounts. Export \
                     it again with --to {target} --rates FILE",
                    active.root.display()
                )));
            }
            (None, _) => {}
        }
    }
    let mut text = String::new();
    match script.dialect {
        Dialect::DuckDb => duckdb(active, script, &mut text)?,
        Dialect::Postgres => postgres(active, script, &mut text)?,
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_column_of_every_table_has_a_type_in_both_engines() {
        let names = Table::ALL
            .into_iter()
            .map(Table::name)
            .chain(["nodes", "fields", "money"]);
        for table in names {
            let schema = schema(table).unwrap();
            assert!(!schema.fields().is_empty(), "{table}");
            for column in schema.fields() {
                for dialect in Dialect::ALL {
                    assert!(
                        column_type(dialect, column.data_type()).is_some(),
                        "{table}.{} is {}",
                        column.name(),
                        column.data_type()
                    );
                }
            }
            // An index names columns the table has. A primary key holds none
            // that can be absent, or PostgreSQL would refuse the load.
            let (key, primary) = key(table).unwrap();
            assert!(!key.is_empty(), "{table}");
            for column in key {
                let field = schema.field_with_name(column).unwrap();
                assert!(!primary || !field.is_nullable(), "{table}.{column}");
            }
            assert_eq!(
                primary,
                !matches!(table, "allocations" | "nodes" | "fields" | "money")
            );
        }
        assert!(schema("elsewhere").is_err());
        assert!(key("elsewhere").is_err());
    }

    #[test]
    fn names_and_text_cannot_leave_their_quotes() {
        assert_eq!(literal("it's"), "'it''s'");
        assert_eq!(identifier("a\"b"), "\"a\"\"b\"");
        assert_eq!(schema_name("iati_2026").unwrap(), "iati_2026");
        for bad in [
            "",
            "Iati",
            "1st",
            "a-b",
            "a b",
            "a\"b",
            "a;drop",
            &"a".repeat(64),
        ] {
            assert!(schema_name(bad).is_err(), "{bad:?}");
        }
        assert!(shell_word("two\nlines").is_err());
        if cfg!(windows) {
            assert_eq!(shell_word("C:\\data set").unwrap(), "\"C:\\data set\"");
            assert!(shell_word("100%").is_err());
        } else {
            assert_eq!(shell_word("/data set").unwrap(), "'/data set'");
            assert_eq!(shell_word("it's").unwrap(), "'it'\\''s'");
            assert_eq!(shell_word("$(id)`id`").unwrap(), "'$(id)`id`'");
        }
    }
}
