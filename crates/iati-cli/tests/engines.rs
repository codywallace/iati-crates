// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! What the command hands to SQL engines and dataframes: the files of one
//! export, the statements that name them and the rows as text.
mod common;
use common::*;
use iati::transform::request::{By, Dialect, Period, Request};
use sha2::{Digest, Sha256};

fn pin(out: &Path) -> String {
    format!(
        "{:x}",
        Sha256::digest(fs::read(out.join("manifest.json")).expect("a manifest"))
    )
}

/// The absolute path a listing gives for a path in the manifest.
fn absolute(out: &Path, path: &str) -> String {
    let root = std::path::absolute(out).expect("an absolute path");
    let place = path.split('/').fold(root, |at, part| at.join(part));
    place.to_str().expect("a UTF-8 test path").to_owned()
}

fn exported(tmp: &Path, extra: &[&str]) -> (PathBuf, PathBuf) {
    let dir = sample_dir(tmp);
    let out = tmp.join("iati-data");
    let run = export(&dir, &out, extra);
    assert_eq!(run.code, 0, "{}", run.err);
    (dir, out)
}

#[test]
fn files_are_listed_exactly_as_the_manifest_names_them() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, out) = exported(tmp.path(), &[]);
    let stored = manifest(&out);

    let lines = iati(&["files", text(&out), "transactions"]);
    assert_eq!(lines.code, 0, "{}", lines.err);
    let expected: Vec<String> = stored.tables["transactions"]
        .files
        .iter()
        .map(|path| absolute(&out, path))
        .collect();
    assert_eq!(lines.out.lines().collect::<Vec<_>>(), expected);
    assert_eq!(
        expected.len(),
        3,
        "the organisation file has no transactions"
    );
    assert!(expected.iter().all(|path| Path::new(path).is_file()));
    assert!(lines.err.is_empty(), "{}", lines.err);

    // Without a table every file is listed under the name of its table.
    let all = iati(&["files", text(&out)]);
    let mut count = 0;
    for line in all.out.lines() {
        let (table, path) = line.split_once('\t').expect("a table and a path");
        let listing = &stored.tables[table];
        assert!(
            listing
                .files
                .iter()
                .any(|listed| absolute(&out, listed) == path),
            "{line}"
        );
        count += 1;
    }
    let listed: usize = stored.tables.values().map(|l| l.files.len()).sum();
    assert_eq!(count, listed);

    // JSON carries the checksum of the manifest the list was taken from, and
    // every table of the dataset, with or without files.
    let json = iati(&["files", text(&out), "--format", "json"]);
    assert_eq!(json.code, 0, "{}", json.err);
    let listing: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(listing["format"], "iati-dataset/v2");
    assert_eq!(listing["manifest_sha256"], pin(&out));
    assert_eq!(listing["complete"], true);
    assert_eq!(
        listing["dataset"],
        std::path::absolute(&out).unwrap().to_str().unwrap()
    );
    let tables = listing["tables"].as_object().unwrap();
    assert_eq!(
        tables.keys().collect::<Vec<_>>(),
        stored.tables.keys().collect::<Vec<_>>()
    );
    assert_eq!(tables["transactions"]["schema"], "transactions/v3");
    assert_eq!(tables["transactions"]["rows"], 10);
    assert_eq!(
        tables["transactions"]["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|path| path.as_str().unwrap().to_owned())
            .collect::<Vec<_>>(),
        expected
    );
    let one = iati(&["files", text(&out), "sectors", "--format", "json"]);
    let listing: serde_json::Value = serde_json::from_str(&one.out).unwrap();
    assert_eq!(
        listing["tables"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["sectors"]
    );

    // A table the dataset does not hold is a mistake in the request.
    let unknown = iati(&["files", text(&out), "valuations"]);
    assert_eq!(unknown.code, 2, "{}", unknown.err);
    assert!(
        unknown.err.contains("no table \"valuations\""),
        "{}",
        unknown.err
    );
    assert!(unknown.out.is_empty());
}

#[test]
fn a_pin_holds_every_step_of_a_load_to_one_export() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, out) = exported(tmp.path(), &[]);
    let first = pin(&out);
    for arguments in [
        vec!["files", text(&out), "--pin", &first],
        vec![
            "files",
            text(&out),
            "transactions",
            "--pin",
            &first.to_uppercase(),
        ],
        vec!["rows", text(&out), "transactions", "--pin", &first],
    ] {
        let run = iati(&arguments);
        assert_eq!(run.code, 0, "{arguments:?}: {}", run.err);
        assert!(!run.out.is_empty());
    }

    // The dataset is exported again with other content. A step that still holds
    // the first pin stops before it writes a single row.
    let education = dir.join("education.xml");
    let xml = fs::read_to_string(&education).unwrap();
    fs::write(&education, xml + "<!-- revised -->\n").unwrap();
    assert_eq!(export(&dir, &out, &[]).code, 0);
    assert_ne!(pin(&out), first);
    for arguments in [
        vec!["files", text(&out), "--pin", &first],
        vec!["rows", text(&out), "transactions", "--pin", &first],
    ] {
        let run = iati(&arguments);
        assert_eq!(run.code, 4, "{arguments:?}: {}", run.err);
        assert!(run.err.contains("exported again"), "{}", run.err);
        assert!(run.out.is_empty(), "{arguments:?}");
    }
    let second = pin(&out);
    assert_eq!(
        iati(&["rows", text(&out), "transactions", "--pin", &second]).code,
        0
    );
}

#[test]
fn rows_are_written_as_text_without_losing_a_value() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    fs::create_dir_all(&inputs).unwrap();
    // A padded type code, a refund, an amount with more places than are stored,
    // a payment without any currency, and a code that needs quoting.
    let pay = |code: &str, currency: Option<&str>, amount: &str| {
        let currency = currency.map_or(String::new(), |c| format!(r#" currency="{c}""#));
        format!(
            r#"<transaction><transaction-type code="{code}"/><transaction-date iso-date="2020-02-29"/><value{currency} value-date="2019-12-31">{amount}</value></transaction>"#
        )
    };
    let body = r#"<recipient-country code="A,&quot;B&quot;" percentage="100"/>"#.to_owned()
        + &pay("3", Some("USD"), "10.50")
        + &pay("3 ", Some("USD"), "-0.000000000001")
        + &pay("3", Some("EUR"), "41.04525792497902")
        + &pay("3", None, "99999999999999999999999999");
    fs::write(
        inputs.join("odd.xml"),
        publication(&[activity("XM-DEMO-ODD", None, &body)]),
    )
    .unwrap();
    let out = tmp.path().join("data");
    assert_eq!(export(&inputs, &out, &[]).code, 0);

    let run = iati(&["rows", text(&out), "transactions"]);
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(run.err.is_empty(), "{}", run.err);
    let rows = csv(&run.out);
    let header: Vec<String> = rows[0].iter().map(|name| name.clone().unwrap()).collect();
    // The columns are the documented ones, in the documented order.
    let schema = iati(&["schema"]);
    let documented: Vec<&str> = schema
        .out
        .split("\n\n")
        .find(|block| block.starts_with("transactions "))
        .expect("the transactions table")
        .lines()
        .skip(3)
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(header, documented);
    let column = |name: &str| -> Vec<Option<String>> {
        let at = header.iter().position(|h| h == name).unwrap();
        rows[1..].iter().map(|row| row[at].clone()).collect()
    };
    let values = |texts: &[Option<&str>]| -> Vec<Option<String>> {
        texts.iter().map(|v| v.map(str::to_owned)).collect()
    };
    assert_eq!(rows.len(), 5);
    // Exact decimals: no exponent, no rounding beyond the stored twelve places.
    assert_eq!(
        column("amount"),
        values(&[
            Some("10.5"),
            Some("-0.000000000001"),
            Some("41.045257924979"),
            Some("99999999999999999999999999"),
        ])
    );
    // The published text of an amount stays beside the stored one.
    assert_eq!(
        column("exact_amount")[2].as_deref(),
        Some("41.04525792497902")
    );
    // An absent currency is an absent value, not an empty text.
    assert_eq!(
        column("currency"),
        values(&[Some("USD"), Some("USD"), Some("EUR"), None])
    );
    // White space in a code survives the text form, in quotes.
    assert_eq!(column("type_code")[1].as_deref(), Some("3 "));
    assert!(run.out.contains(",\"3 \","), "{}", run.out);
    assert_eq!(column("transaction_date"), values(&[Some("2020-02-29"); 4]));
    assert_eq!(column("value_date"), values(&[Some("2019-12-31"); 4]));
    assert_eq!(
        column("transaction_ordinal"),
        values(&[Some("1"), Some("2"), Some("3"), Some("4")])
    );

    // A code with a comma and quotes stays one field.
    let recipients = iati(&["rows", text(&out), "recipients"]);
    let rows = csv(&recipients.out);
    let at = rows[0]
        .iter()
        .position(|h| h.as_deref() == Some("code"))
        .unwrap();
    assert!(
        rows[1..]
            .iter()
            .all(|row| row[at].as_deref() == Some("A,\"B\""))
    );
    assert!(rows[1..].iter().all(|row| row.len() == rows[0].len()));

    // Every table gives as many rows as the manifest records, and a table
    // without files gives its header alone.
    let stored = manifest(&out);
    for (table, listing) in &stored.tables {
        let run = iati(&["rows", text(&out), table]);
        assert_eq!(run.code, 0, "{table}: {}", run.err);
        let rows = csv(&run.out);
        assert_eq!(rows.len() as u64 - 1, listing.rows, "{table}");
    }
    let plain_inputs = tmp.path().join("plain-in");
    two_publications(&plain_inputs);
    let plain = tmp.path().join("plain");
    assert_eq!(export(&plain_inputs, &plain, &[]).code, 0);
    assert!(manifest(&plain).tables["allocations"].files.is_empty());
    let empty = iati(&["rows", text(&plain), "allocations"]);
    assert_eq!(empty.code, 0, "{}", empty.err);
    assert_eq!(empty.out.lines().count(), 1, "{}", empty.out);
    assert!(
        empty.out.starts_with("snapshot,dataset,activity_ordinal,"),
        "{}",
        empty.out
    );
    let unknown = iati(&["rows", text(&out), "valuations"]);
    assert_eq!(unknown.code, 2, "{}", unknown.err);
    assert!(unknown.out.is_empty());

    // A listed file that has gone missing, or holds other rows than the manifest
    // records, fails the command. A loader that checks the exit code loads nothing.
    let file = file_of(&out, "transactions", "odd");
    let kept = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    let missing = iati(&["rows", text(&out), "transactions"]);
    assert_eq!(missing.code, 4, "{}", missing.err);
    assert!(
        missing.err.contains("not the whole table"),
        "{}",
        missing.err
    );
    fs::write(&file, fs::read(file_of(&out, "recipients", "odd")).unwrap()).unwrap();
    let other = iati(&["rows", text(&out), "transactions"]);
    assert_eq!(other.code, 4, "{}", other.err);
    assert!(other.err.contains("columns"), "{}", other.err);
    fs::write(&file, kept).unwrap();
    assert_eq!(iati(&["rows", text(&out), "transactions"]).code, 0);
}

#[test]
fn duckdb_views_name_the_files_of_one_export() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, out) = exported(tmp.path(), &[]);
    let stored = manifest(&out);
    let run = iati(&["sql", text(&out)]);
    assert_eq!(run.code, 0, "{}", run.err);
    let script = run.out;
    assert!(
        script.contains(&format!("-- manifest  sha256 {}", pin(&out))),
        "{script}"
    );
    assert!(script.contains("BEGIN TRANSACTION;") && script.contains("COMMIT;"));
    for (table, listing) in &stored.tables {
        let start = script
            .find(&format!("CREATE OR REPLACE VIEW \"{table}\" AS"))
            .unwrap_or_else(|| panic!("no view for {table}"));
        let statement = &script[start..start + script[start..].find(";\n").unwrap()];
        // Each view reads exactly the listed files. None is found by a pattern.
        let named: Vec<&str> = statement
            .lines()
            .filter_map(|line| line.trim().strip_prefix('\''))
            .map(|line| line.trim_end_matches(',').trim_end_matches('\''))
            .collect();
        let expected: Vec<String> = listing
            .files
            .iter()
            .map(|path| absolute(&out, path).replace('\\', "/"))
            .collect();
        assert_eq!(named, expected, "{table}");
        assert!(!statement.contains('*') || statement.contains("SELECT * FROM read_parquet(["));
        assert!(!statement.contains("*.parquet"), "{statement}");
        assert!(!listing.files.is_empty(), "{table}");
    }
    // A table without rows has no files. It is still a table with its columns,
    // so a query over it returns nothing where a missing view would fail.
    let plain_inputs = tmp.path().join("plain-in");
    two_publications(&plain_inputs);
    let plain = tmp.path().join("plain");
    assert_eq!(export(&plain_inputs, &plain, &[]).code, 0);
    assert!(manifest(&plain).tables["allocations"].files.is_empty());
    let views = iati(&["sql", text(&plain)]).out;
    let start = views
        .find("CREATE OR REPLACE VIEW \"allocations\" AS")
        .expect("a view for the empty table");
    let statement = &views[start..start + views[start..].find(";\n").unwrap()];
    assert!(statement.ends_with("WHERE false"), "{statement}");
    assert!(
        statement.contains("CAST(NULL AS VARCHAR) AS \"snapshot\"")
            && statement.contains("CAST(NULL AS UBIGINT) AS \"activity_ordinal\"")
            && statement.contains("CAST(NULL AS DECIMAL(31,28)) AS \"percentage\""),
        "{statement}"
    );

    // The totals statement is the one the library writes for the same question.
    let asked = iati(&[
        "sql",
        text(&out),
        "--totals",
        "--type",
        "3",
        "--by",
        "recipient",
        "--period",
        "quarter",
    ]);
    assert_eq!(asked.code, 0, "{}", asked.err);
    let request = Request {
        only: Some("3".into()),
        period: Period::Quarter,
        by: By::Recipient,
        target: None,
    };
    assert!(asked.out.starts_with(&script), "the views come first");
    assert_eq!(
        asked.out[script.len()..].trim_end(),
        request.sql(Dialect::DuckDb).trim_end()
    );

    // A schema keeps the views apart from anything else in the database.
    let schema = iati(&["sql", text(&out), "--schema", "aid", "--totals"]);
    assert!(schema.out.contains("CREATE SCHEMA IF NOT EXISTS \"aid\";"));
    assert!(
        schema
            .out
            .contains("CREATE OR REPLACE VIEW \"aid\".\"transactions\" AS")
    );
    assert!(schema.out.contains("USE \"aid\";"));
    for bad in ["Aid", "1aid", "a-b", "a\"; DROP TABLE x; --"] {
        let refused = iati(&["sql", text(&out), "--schema", bad]);
        assert_eq!(refused.code, 2, "{bad}: {}", refused.err);
        assert!(refused.out.is_empty());
    }

    // A converted answer needs converted amounts in the dataset.
    let unpriced = iati(&["sql", text(&out), "--totals", "--to", "USD"]);
    assert_eq!(unpriced.code, 2, "{}", unpriced.err);
    assert!(
        unpriced.err.contains("exported without rates"),
        "{}",
        unpriced.err
    );
    assert!(unpriced.out.is_empty());
    // An option of the question without the question is a mistake.
    assert_eq!(iati(&["sql", text(&out), "--type", "3"]).code, 2);
}

#[test]
fn a_converted_question_follows_the_target_of_the_export() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let out = tmp.path().join("priced");
    let rates = dir.join("rates.json");
    let priced = export(&dir, &out, &["--to", "USD", "--rates", text(&rates)]);
    assert_eq!(priced.code, 0, "{}", priced.err);
    let asked = iati(&["sql", text(&out), "--totals", "--to", "usd", "--type", "3"]);
    assert_eq!(asked.code, 0, "{}", asked.err);
    let request = Request {
        only: Some("3".into()),
        target: Some("USD".into()),
        ..Request::default()
    };
    assert!(
        asked
            .out
            .trim_end()
            .ends_with(request.sql(Dialect::DuckDb).trim_end()),
        "{}",
        asked.out
    );
    assert!(
        asked
            .out
            .contains("CREATE OR REPLACE VIEW \"valuations\" AS SELECT * FROM read_parquet([")
    );
    let other = iati(&["sql", text(&out), "--totals", "--to", "EUR"]);
    assert_eq!(other.code, 2, "{}", other.err);
    assert!(
        other.err.contains("converted to USD, not EUR"),
        "{}",
        other.err
    );
}

#[test]
fn a_postgresql_load_is_one_transaction_pinned_to_one_export() {
    let tmp = tempfile::tempdir().unwrap();
    // A directory name with a quote and a space, as people make them.
    let home = tmp.path().join("it's here");
    fs::create_dir_all(&home).unwrap();
    let (_, out) = exported(&home, &["--full"]);
    let stored = manifest(&out);
    let run = iati(&[
        "sql",
        text(&out),
        "--dialect",
        "postgres",
        "--program",
        "iati",
    ]);
    assert_eq!(run.code, 0, "{}", run.err);
    let script = run.out;
    let lines: Vec<&str> = script.lines().collect();
    let position = |wanted: &str| {
        lines
            .iter()
            .position(|line| *line == wanted)
            .unwrap_or_else(|| panic!("no line {wanted:?} in\n{script}"))
    };
    // Any failure stops the script inside the transaction, so nothing is kept.
    let (stop, begin, commit) = (
        position("\\set ON_ERROR_STOP on"),
        position("BEGIN;"),
        position("COMMIT;"),
    );
    assert!(stop < begin && begin < commit);
    let sha = pin(&out);
    let root = std::path::absolute(&out).unwrap();
    let root = root.to_str().unwrap();
    for (table, listing) in &stored.tables {
        let create = position(&format!("CREATE TABLE \"iati\".\"{table}\" ("));
        let drop_at = position(&format!("DROP TABLE IF EXISTS \"iati\".\"{table}\";"));
        assert!(
            begin < drop_at && drop_at < create && create < commit,
            "{table}"
        );
        let copy: Vec<&str> = lines
            .iter()
            .filter(|line| line.starts_with(&format!("\\copy \"iati\".\"{table}\" FROM PROGRAM ")))
            .copied()
            .collect();
        if listing.files.is_empty() {
            assert!(copy.is_empty(), "{table}");
            continue;
        }
        assert_eq!(copy.len(), 1, "{table}");
        // The loader is told which export to read. Its words are quoted for the
        // shell and then for psql, so the directory name stays one argument.
        let command = if cfg!(windows) {
            format!("\"iati\" rows \"{root}\" {table} --pin {sha}")
        } else {
            format!(
                "'iati' rows '{}' {table} --pin {sha}",
                root.replace('\'', "'\\''")
            )
        };
        assert_eq!(
            copy[0],
            format!(
                "\\copy \"iati\".\"{table}\" FROM PROGRAM '{}' WITH (FORMAT csv, HEADER true)",
                command.replace('\'', "''")
            )
        );
        let at = lines.iter().position(|line| *line == copy[0]).unwrap();
        assert!(create < at && at < commit, "{table}");
    }
    // Exact types, and required columns stay required.
    assert!(
        script.contains("  \"amount\" numeric(38,12) NOT NULL"),
        "{script}"
    );
    assert!(
        script.contains("  \"percentage\" numeric(31,28)"),
        "{script}"
    );
    assert!(
        script.contains("  \"transaction_date\" date NOT NULL"),
        "{script}"
    );
    assert!(
        script.contains("  \"activity_ordinal\" bigint NOT NULL"),
        "{script}"
    );
    assert!(script.contains("  \"currency\" text,"), "{script}");
    // A table of the same name that the command did not load is left alone.
    assert!(script.contains("was not loaded by iati sql"), "{script}");
    assert!(
        script.contains(&format!(
            "COMMENT ON TABLE \"iati\".\"transactions\" IS 'iati-dataset/v2 transactions/v3 manifest {sha}';"
        )),
        "{script}"
    );
    assert!(!script.contains("PRIMARY KEY") && !script.contains("CREATE INDEX"));

    // Keys are added after the rows, where they are cheapest to build.
    let keyed = iati(&[
        "sql",
        text(&out),
        "--dialect",
        "postgres",
        "--schema",
        "aid_2026",
        "--keys",
        "--totals",
        "--type",
        "3",
    ]);
    assert_eq!(keyed.code, 0, "{}", keyed.err);
    let key = "ALTER TABLE \"aid_2026\".\"transactions\" ADD PRIMARY KEY (\"snapshot\", \"dataset\", \"activity_ordinal\", \"transaction_ordinal\");";
    let copy_at = keyed
        .out
        .find("\\copy \"aid_2026\".\"transactions\"")
        .unwrap();
    assert!(keyed.out.find(key).unwrap() > copy_at, "{}", keyed.out);
    // An allocation of a whole activity has no transaction ordinal, so that
    // table is indexed and has no primary key.
    assert!(
        keyed
            .out
            .contains("CREATE INDEX ON \"aid_2026\".\"allocations\" ("),
        "{}",
        keyed.out
    );
    assert!(
        keyed
            .out
            .contains("CREATE INDEX ON \"aid_2026\".\"nodes\" (\"snapshot\", \"dataset\", \"record_ordinal\");"),
        "{}",
        keyed.out
    );
    let request = Request {
        only: Some("3".into()),
        ..Request::default()
    };
    assert!(
        keyed
            .out
            .trim_end()
            .ends_with(request.sql(Dialect::Postgres).trim_end()),
        "{}",
        keyed.out
    );
    assert!(keyed.out.contains("SET search_path TO \"aid_2026\";"));
    // Without --program the script runs this very executable.
    let own = iati(&["sql", text(&out), "--dialect", "postgres"]);
    assert!(
        own.out.contains(env!("CARGO_BIN_EXE_iati")) || cfg!(windows),
        "{}",
        own.out
    );
}
