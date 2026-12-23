// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! The `iati` command on synthetic publications: first answers, safe replay,
//! refused inputs, failed writes and the destination policy.
mod common;
use common::*;

#[test]
fn the_bundled_sample_answers_the_first_question() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("iati-sample");
    let made = iati(&["sample", text(&dir)]);
    assert_eq!(made.code, 0, "{}", made.err);
    assert!(made.out.contains("Next: iati totals"));

    let education = dir.join("education.xml");
    let run = iati(&["totals", text(&education), "--type", "3", "--format", "csv"]);
    assert_eq!(run.code, 0, "{}", run.err);
    assert_eq!(
        run.out,
        "type,period,currency,transactions,amount\n3,2020,GBP,1,100\n3,2020,USD,1,-20\n"
    );
    // Diagnostics go to standard error and leave the answer machine-readable.
    assert!(
        run.err.contains("2 of 2 transactions selected"),
        "{}",
        run.err
    );

    let table = iati(&["totals", text(&education), "--type", "3"]);
    assert!(
        table
            .out
            .lines()
            .any(|l| l.split_whitespace().eq(["3", "2020", "USD", "1", "-20"]))
    );

    // Existing files are never overwritten silently.
    let again = iati(&["sample", text(&dir)]);
    assert_eq!(again.code, 4);
    assert_eq!(iati(&["sample", text(&dir), "--force"]).code, 0);
}

#[test]
fn transaction_dates_report_and_value_dates_price() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let input = dir.join("value-dates.xml");
    let native = iati(&["totals", text(&input), "--type", "3", "--format", "csv"]);
    assert_eq!(native.code, 0, "{}", native.err);
    // The third payment inherits GBP from its activity.
    assert_eq!(
        native.out,
        "type,period,currency,transactions,amount\n3,2017,CNY,2,350070\n3,2017,GBP,1,800\n"
    );
    let rates = dir.join("rates.json");
    let converted = iati(&[
        "totals",
        text(&input),
        "--type",
        "3",
        "--to",
        "USD",
        "--rates",
        text(&rates),
        "--format",
        "csv",
    ]);
    assert_eq!(converted.code, 0, "{}", converted.err);
    // 350000 / 7 + 70 / 5 + 800 / 0.8, priced in 2016 and reported in 2017.
    assert_eq!(
        converted.out,
        "type,period,currency,transactions,amount\n3,2017,USD,3,51014\n"
    );
    assert!(
        converted.err.contains("3 converted to USD"),
        "{}",
        converted.err
    );
    assert!(converted.err.contains("0 excluded"), "{}", converted.err);
}

#[test]
fn a_shared_payment_is_divided_once() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let shared = dir.join("shared-countries.xml");
    let run = iati(&[
        "totals",
        text(&shared),
        "--type",
        "3",
        "--by",
        "recipient",
        "--period",
        "all",
        "--format",
        "csv",
    ]);
    assert_eq!(run.code, 0, "{}", run.err);
    // USD 500 is shared 60 to 40. Zambia also takes -20 and 75 whole. 200 + 355 = 555.
    assert_eq!(
        run.out,
        "type,recipient,vocabulary,basis,currency,transactions,amount\n3,MW,,,USD,1,200\n3,ZM,,,GBP,1,100\n3,ZM,,,USD,3,355\n"
    );
    assert!(
        run.err.contains("4 of 5 transactions selected"),
        "{}",
        run.err
    );

    let sectors = iati(&[
        "totals",
        text(&dir.join("education.xml")),
        "--type",
        "3",
        "--by",
        "sector",
        "--format",
        "csv",
    ]);
    assert_eq!(
        sectors.out,
        "type,period,sector,vocabulary,basis,currency,transactions,amount\n3,2020,11110,1,,GBP,1,60\n3,2020,11110,1,,USD,1,-12\n3,2020,11120,1,,GBP,1,40\n3,2020,11120,1,,USD,1,-8\n"
    );
    // Two payments were selected, however many sector rows they produce.
    assert!(
        sectors.err.contains("2 of 2 transactions selected"),
        "{}",
        sectors.err
    );
}

#[test]
fn publication_text_cannot_break_a_csv_row_or_a_terminal() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    fs::create_dir_all(&inputs).unwrap();
    // A comma, quotes and a line break in one code. A control sequence in another
    // and in an identifier: U+009B starts a terminal command without an escape byte.
    let codes = [
        r#"<recipient-country code="1027 - Eastern Africa, &quot;Regional&quot;&#10;x" percentage="50"/>"#,
        r#"<recipient-country code="K&#x9b;2JE" percentage="30"/>"#,
        r#"<recipient-country code="TZ" percentage="20"/>"#,
    ]
    .concat();
    let body = codes + &payment("2020-02-01", "2020-02-01", None, "10");
    // Percentages that do not reach 100 leave the second activity's payment unresolved.
    let partial = r#"<recipient-country code="KE" percentage="40"/><recipient-country code="TZ" percentage="40"/>"#
        .to_owned()
        + &payment("2020-02-01", "2020-02-01", None, "7");
    fs::write(
        inputs.join("odd.xml"),
        publication(&[
            activity("XM-DEMO-ODD", Some("USD"), &body),
            activity("XM-DEMO-PARTIAL", Some("USD"), &partial),
            activity(
                "XM-DEMO-NONE",
                Some("USD"),
                &payment("2020-02-01", "2020-02-01", None, "3"),
            ),
        ]),
    )
    .unwrap();

    let by = ["--by", "recipient", "--period", "all"];
    let csv = iati(&[&["totals", text(&inputs), "--format", "csv"][..], &by[..]].concat());
    assert_eq!(csv.code, 0, "{}", csv.err);
    // The file keeps the published text exactly. Quoting keeps each row whole, and
    // the two kinds of unattributed amount stay apart.
    let expected = [
        "type,recipient,vocabulary,basis,currency,transactions,amount\n",
        "3,,,undeclared,USD,1,3\n",
        "3,,,unresolved,USD,1,7\n",
        "3,\"1027 - Eastern Africa, \"\"Regional\"\"\nx\",,,USD,1,5\n",
        "3,K\u{9b}2JE,,,USD,1,3\n",
        "3,TZ,,,USD,1,2\n",
    ]
    .concat();
    assert_eq!(csv.out, expected);

    // A table is for reading, so nothing in it may drive the terminal.
    let table = iati(&[&["totals", text(&inputs)][..], &by[..]].concat());
    assert_eq!(table.code, 0, "{}", table.err);
    assert!(table.out.contains("K\\u{9b}2JE"), "{}", table.out);
    assert!(table.out.contains("\"Regional\"\\u{a}x"), "{}", table.out);
    assert!(table.out.contains("(undeclared)") && table.out.contains("(unresolved)"));
    assert!(!table.out.contains('\u{9b}'));
    assert_eq!(table.out.lines().count(), 6, "{}", table.out);

    // The same holds for a diagnostic that quotes an identifier.
    fs::write(
        inputs.join("refused.xml"),
        publication(&[activity(
            "XM-\u{9b}31mDEMO",
            Some("USD"),
            &payment(
                "2020-02-01",
                "2020-02-01",
                None,
                "100000000000000000000000000",
            ),
        )]),
    )
    .unwrap();
    for arguments in [
        vec!["totals", text(&inputs)],
        vec!["totals", text(&inputs), "--skip-refused"],
    ] {
        let refused = iati(&arguments);
        assert_eq!(refused.code, 3, "{}", refused.err);
        assert!(refused.err.contains("XM-\\u{9b}31mDEMO"), "{}", refused.err);
        assert!(!refused.err.contains('\u{9b}'), "{}", refused.err);
    }
    let out = tmp.path().join("data");
    let export = iati(&["export", text(&inputs), "--out", text(&out)]);
    assert_eq!(export.code, 3, "{}", export.err);
    assert!(export.err.contains("XM-\\u{9b}31mDEMO") && !export.err.contains('\u{9b}'));
}

#[test]
fn an_export_replays_without_double_counting() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let out = tmp.path().join("data");
    let first = iati(&["export", text(&dir), "--out", text(&out), "--full"]);
    assert_eq!(first.code, 0, "{}", first.err);
    assert!(
        first.out.contains("4 written, 0 unchanged"),
        "{}",
        first.out
    );

    let stored_manifest = manifest(&out);
    let stored = &stored_manifest;
    assert!(stored.complete);
    assert_eq!(stored.format, "iati-dataset/v2");
    assert_eq!(
        (
            stored.summary.activities,
            stored.summary.transactions,
            stored.summary.organisations
        ),
        (4, 10, 1)
    );
    let totals: Vec<_> = stored
        .totals
        .iter()
        .map(|t| {
            (
                t.type_code.as_str(),
                t.currency.as_deref(),
                t.transactions,
                t.amount.as_str(),
            )
        })
        .collect();
    assert_eq!(
        totals,
        [
            ("3", Some("CNY"), 2, "350070"),
            ("3", Some("GBP"), 3, "1000"),
            ("3", Some("USD"), 4, "535"),
            ("4", Some("USD"), 1, "30"),
        ]
    );

    // The files hold what the manifest promises.
    let mut rows = 0;
    for publication in &stored.publications {
        assert_eq!(publication.status, Status::Current);
        for (table, file) in &publication.files {
            let found: usize = batches(&out.join(&file.path))
                .iter()
                .map(|b| b.num_rows())
                .sum();
            assert_eq!(
                found as u64, file.rows,
                "{table} of {}",
                publication.dataset
            );
        }
        rows += publication.files.get("transactions").map_or(0, |f| f.rows);
    }
    assert_eq!(rows, 10);
    // The full activity and organisation records hold ten monetary occurrences.
    let money = |dataset: &str| {
        let p = stored
            .publications
            .iter()
            .find(|p| p.dataset == dataset)
            .unwrap();
        p.files["money"].rows
    };
    assert_eq!(money("education") + money("organisation"), 10);
    // An organisation file has no transactions, so it adds no analyst partitions.
    let organisation = stored
        .publications
        .iter()
        .find(|p| p.dataset == "organisation")
        .unwrap();
    assert_eq!(
        organisation
            .files
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["fields", "money", "nodes"]
    );

    // A filter matching both sectors still leaves two payments.
    let sectors = batches(&file_of(&out, "sectors", "education"));
    let sectors = &sectors[0];
    assert_eq!(
        strings(sectors, "code"),
        [
            Some("11110".into()),
            Some("11120".into()),
            Some("11110".into()),
            Some("11120".into())
        ]
    );
    let mut payments = numbers(sectors, "transaction_ordinal");
    payments.dedup();
    assert_eq!(payments, [1, 2]);
    assert_eq!(
        amounts(sectors, "amount"),
        [60 * UNIT, 40 * UNIT, -12 * UNIT, -8 * UNIT]
    );

    let before = tree(&out);
    let second = iati(&["export", text(&dir), "--out", text(&out), "--full"]);
    assert_eq!(second.code, 0, "{}", second.err);
    assert!(
        second.out.contains("0 written, 4 unchanged"),
        "{}",
        second.out
    );
    assert_eq!(tree(&out), before, "a replay changes no byte");
    // Nothing but the manifest and the files it lists is in the directory.
    assert_eq!(active(&out), before);
    // Every engine that follows the manifest adds up what the manifest records.
    assert_eq!(summed(&out), recorded(&stored_manifest));
    // The manifest names the build that wrote it and the libraries it links.
    let generator = &stored_manifest.generator;
    assert_eq!(generator.name, "iati");
    assert_eq!(generator.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(generator.build, iati_cli::BUILD);
    for library in ["iati-arrow", "iati-transform", "iati-types", "iati-xml"] {
        assert!(generator.crates.contains_key(library), "{library}");
    }
    let version = iati(&["--version"]);
    assert_eq!(
        version.out,
        format!("iati {} ({})\n", generator.version, generator.build)
    );
    let build = generator.build.as_str();
    let hex = |text: &str, length: usize| {
        text.len() == length && text.bytes().all(|b| b.is_ascii_hexdigit())
    };
    assert!(
        build.strip_prefix("source:").is_some_and(|d| hex(d, 16))
            || build.strip_prefix("commit:").is_some_and(|d| hex(d, 40)),
        "{build}"
    );

    let verified = iati(&["verify", text(&out)]);
    assert_eq!(verified.code, 0, "{}", verified.err);
    assert!(!verified.out.contains("note:"), "{}", verified.out);
}

#[test]
fn a_changed_publication_replaces_only_its_own_rows() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let out = tmp.path().join("data");
    assert_eq!(export(&dir, &out, &[]).code, 0);
    let before = tree(&out);
    let old = listed(&out, "transactions", "education");

    // The publisher withdraws the negative payment.
    let education = dir.join("education.xml");
    let xml = fs::read_to_string(&education).unwrap();
    let start = xml.find(r#"<transaction ref="T2">"#).unwrap();
    let end = start + xml[start..].find("</transaction>").unwrap() + "</transaction>".len();
    fs::write(&education, format!("{}{}", &xml[..start], &xml[end..])).unwrap();

    let update = export(&dir, &out, &[]);
    assert_eq!(update.code, 0, "{}", update.err);
    assert!(
        update.out.contains("1 written, 3 unchanged"),
        "{}",
        update.out
    );
    let after = tree(&out);
    // New rows arrive under a new name. No stored file is ever changed in place.
    let new = listed(&out, "transactions", "education");
    assert_ne!(new, old);
    assert!(!after.contains_key(&old), "{old} was retired and removed");
    for (path, bytes) in &before {
        if path != "manifest.json" && after.contains_key(path) {
            assert_eq!(bytes, &after[path], "{path} was changed in place");
        }
    }
    // Every file of the other publications is where it was.
    for path in before.keys().filter(|path| !path.contains("/education.")) {
        assert!(
            path == "manifest.json" || after.contains_key(path),
            "{path}"
        );
    }
    // The snapshot is the checksum of the publication, so each of its rows changed.
    for table in ["activities", "transactions", "sectors", "recipients"] {
        assert!(!before.contains_key(&listed(&out, table, "education")));
    }

    // The stale row is gone and the totals follow.
    let transactions = batches(&file_of(&out, "transactions", "education"));
    assert_eq!(transactions.iter().map(|b| b.num_rows()).sum::<usize>(), 1);
    let stored = manifest(&out);
    let usd = stored
        .totals
        .iter()
        .find(|t| t.type_code == "3" && t.currency.as_deref() == Some("USD"))
        .unwrap();
    assert_eq!((usd.transactions, usd.amount.as_str()), (3, "555"));
    assert_eq!(summed(&out), recorded(&stored));

    // An incremental update equals a clean export of the same inputs, byte for byte.
    let clean = tmp.path().join("clean");
    assert_eq!(export(&dir, &clean, &[]).code, 0);
    assert_eq!(tree(&clean), after);
}

#[test]
fn a_refused_input_publishes_nothing_by_default() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (_, b) = two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let before = tree(&out);

    // A valid first activity, then a date that does not exist.
    let good = payment("2021-03-01", "2021-03-01", Some("EUR"), "7");
    let bad = payment("2021-13-01", "2021-03-01", Some("EUR"), "9");
    fs::write(
        &b,
        publication(&[
            activity("XM-DEMO-B", Some("USD"), &good),
            activity("XM-DEMO-C", Some("USD"), &bad),
        ]),
    )
    .unwrap();

    let refused = iati(&["export", text(&inputs), "--out", text(&out)]);
    assert_eq!(refused.code, 3, "{}", refused.err);
    assert!(refused.err.contains("b.xml"), "{}", refused.err);
    assert!(
        refused.err.contains("Nothing was published"),
        "{}",
        refused.err
    );
    assert_eq!(
        tree(&out),
        before,
        "a refused run leaves the dataset untouched"
    );

    // A new destination is not created for a refused run.
    let fresh = tmp.path().join("fresh");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&fresh)]).code,
        3
    );
    assert!(!fresh.exists());

    // Asked to continue, the last accepted rows stay and are marked stale.
    let partial = iati(&[
        "export",
        text(&inputs),
        "--out",
        text(&out),
        "--skip-refused",
    ]);
    assert_eq!(partial.code, 3, "{}", partial.err);
    let stored = manifest(&out);
    assert!(!stored.complete);
    assert_eq!(
        (
            stored.summary.current,
            stored.summary.stale,
            stored.summary.rejected
        ),
        (1, 1, 0)
    );
    let stale = stored
        .publications
        .iter()
        .find(|p| p.dataset == "b")
        .unwrap();
    assert_eq!(stale.status, Status::Stale);
    let reason = stale
        .refused
        .as_ref()
        .expect("why the newer bytes were refused");
    assert!(
        reason.error.contains("XM-DEMO-C") || reason.error.contains("activity"),
        "{}",
        reason.error
    );
    assert_ne!(reason.source.sha256, stale.source.sha256);
    let after = tree(&out);
    let kept = listed(&out, "transactions", "b");
    assert_eq!(after[&kept], before[&kept]);
    let verified = iati(&["verify", text(&out)]);
    assert_eq!(verified.code, 0, "{}", verified.err);
    assert!(verified.out.contains("incomplete"), "{}", verified.out);

    // With nothing accepted before, a refused publication has no rows at all.
    let partial_fresh = iati(&[
        "export",
        text(&inputs),
        "--out",
        text(&fresh),
        "--skip-refused",
    ]);
    assert_eq!(partial_fresh.code, 3);
    let stored = manifest(&fresh);
    let rejected = stored
        .publications
        .iter()
        .find(|p| p.dataset == "b")
        .unwrap();
    assert_eq!(rejected.status, Status::Rejected);
    assert!(rejected.files.is_empty());
    assert!(tree(&fresh).keys().all(|path| !path.contains("/b.")));

    // A truncated download is refused in the same way.
    let whole = publication(&[activity("XM-DEMO-B", Some("USD"), &good)]);
    fs::write(&b, &whole[..whole.len() - 40]).unwrap();
    let truncated = iati(&["export", text(&inputs), "--out", text(&out)]);
    assert_eq!(truncated.code, 3, "{}", truncated.err);
    assert_eq!(tree(&out), after);

    // Once the publisher corrects the file the dataset is complete again.
    fs::write(&b, whole).unwrap();
    let fixed = iati(&["export", text(&inputs), "--out", text(&out)]);
    assert_eq!(fixed.code, 0, "{}", fixed.err);
    let stored = manifest(&out);
    assert!(stored.complete);
    assert!(
        stored
            .publications
            .iter()
            .all(|p| p.status == Status::Current && p.refused.is_none())
    );
}

#[test]
fn a_failed_write_keeps_the_last_export_whole_and_a_rerun_finishes() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (a, _) = two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(export(&inputs, &out, &[]).code, 0);
    let committed = active(&out);
    let totals = summed(&out);

    let changed = payment("2020-02-01", "2020-02-01", None, "99");
    fs::write(
        &a,
        publication(&[activity("XM-DEMO-A", Some("USD"), &changed)]),
    )
    .unwrap();
    // Where the new rows will go is known from a clean export of the same input.
    // A directory in that place cannot be replaced, so the run fails part way:
    // some new files are stored and the manifest is not yet replaced.
    let clean = tmp.path().join("clean");
    assert_eq!(export(&inputs, &clean, &[]).code, 0);
    let target = listed(&clean, "transactions", "a");
    let blocked = out.join(&target);
    fs::create_dir(&blocked).unwrap();
    fs::write(blocked.join("in-the-way"), b"x").unwrap();

    let failed = export(&inputs, &out, &[]);
    assert_eq!(failed.code, 1, "{}", failed.err);
    assert!(failed.err.contains("transactions"), "{}", failed.err);
    // The previous export is whole: the manifest is replaced last, and none of
    // the files it lists was touched. A reader notices nothing.
    assert_eq!(active(&out), committed);
    assert_eq!(summed(&out), totals);
    let verified = iati(&["verify", text(&out)]);
    assert_eq!(verified.code, 0, "{}", verified.err);
    assert!(!out.join(".staging").exists());

    fs::remove_dir_all(&blocked).unwrap();
    let repaired = export(&inputs, &out, &[]);
    assert_eq!(repaired.code, 0, "{}", repaired.err);
    assert_eq!(iati(&["verify", text(&out)]).code, 0);
    assert_eq!(tree(&out), tree(&clean));
}

#[test]
fn the_destination_must_be_new_empty_or_a_dataset() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    two_publications(&inputs);

    let occupied = tmp.path().join("occupied");
    fs::create_dir(&occupied).unwrap();
    fs::write(occupied.join("notes.txt"), b"mine").unwrap();
    let refused = iati(&["export", text(&inputs), "--out", text(&occupied)]);
    assert_eq!(refused.code, 4, "{}", refused.err);
    assert_eq!(tree(&occupied).keys().collect::<Vec<_>>(), ["notes.txt"]);

    let file = tmp.path().join("file");
    fs::write(&file, b"x").unwrap();
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&file)]).code,
        4
    );

    let empty = tmp.path().join("empty");
    fs::create_dir(&empty).unwrap();
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&empty)]).code,
        0
    );

    // A manifest from another format is never overwritten.
    let foreign = tmp.path().join("foreign");
    fs::create_dir(&foreign).unwrap();
    fs::write(
        foreign.join("manifest.json"),
        br#"{"format":"something-else"}"#,
    )
    .unwrap();
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&foreign)]).code,
        4
    );

    // A dataset from a development build before the first release is named as
    // such, with the way forward. Nothing in it is read, changed or removed.
    let prototype = tmp.path().join("prototype");
    fs::create_dir_all(prototype.join("transactions")).unwrap();
    fs::write(prototype.join("transactions/a.parquet"), b"old rows").unwrap();
    fs::write(
        prototype.join("manifest.json"),
        br#"{"format":"iati-dataset/v1","generator":"iati 0.2.0","publications":[]}"#,
    )
    .unwrap();
    let kept = tree(&prototype);
    for arguments in [
        vec!["export", text(&inputs), "--out", text(&prototype)],
        vec!["verify", text(&prototype)],
        vec!["files", text(&prototype)],
        vec!["sql", text(&prototype)],
        vec!["rows", text(&prototype), "transactions"],
    ] {
        let run = iati(&arguments);
        assert_eq!(run.code, 4, "{arguments:?}: {}", run.err);
        assert!(run.err.contains("prototype"), "{}", run.err);
        assert!(run.err.contains("new directory"), "{}", run.err);
        assert!(run.out.is_empty(), "{arguments:?}");
    }
    assert_eq!(tree(&prototype), kept);

    assert_eq!(iati(&["verify", text(&occupied)]).code, 4);
}

#[test]
fn one_writer_at_a_time() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let held = fs::File::options()
        .write(true)
        .open(out.join(".lock"))
        .unwrap();
    held.try_lock().expect("the lock is free between runs");
    let blocked = iati(&["export", text(&inputs), "--out", text(&out)]);
    assert_eq!(blocked.code, 4, "{}", blocked.err);
    assert!(blocked.err.contains("another export"), "{}", blocked.err);
    drop(held);
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
}

#[test]
fn repeated_identifiers_stay_distinct_occurrences() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("repeated.xml");
    let ten = payment("2020-05-01", "2020-05-01", None, "10");
    fs::write(
        &input,
        publication(&[
            activity("XM-DEMO-SAME", Some("USD"), &ten),
            activity("XM-DEMO-SAME", Some("USD"), &ten),
        ]),
    )
    .unwrap();
    let run = iati(&["totals", text(&input), "--format", "csv"]);
    assert_eq!(
        run.out,
        "type,period,currency,transactions,amount\n3,2020,USD,2,20\n"
    );

    let out = tmp.path().join("data");
    assert_eq!(iati(&["export", text(&input), "--out", text(&out)]).code, 0);
    let activities = batches(&file_of(&out, "activities", "repeated"));
    assert_eq!(numbers(&activities[0], "activity_ordinal"), [1, 2]);
    assert_eq!(
        strings(&activities[0], "activity_id"),
        [Some("XM-DEMO-SAME".into()), Some("XM-DEMO-SAME".into())]
    );
}

#[test]
fn missing_currencies_and_rates_are_reported_not_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let input = tmp.path().join("gaps.xml");
    let body = [
        payment("2020-05-01", "2016-01-15", Some("CNY"), "700"),
        payment("2020-05-01", "2016-01-15", None, "5"),
        payment("2020-05-01", "1990-01-15", Some("CNY"), "7"),
    ]
    .concat();
    fs::write(
        &input,
        publication(&[activity("XM-DEMO-GAPS", None, &body)]),
    )
    .unwrap();

    let native = iati(&["totals", text(&input), "--format", "csv"]);
    assert_eq!(native.code, 0, "{}", native.err);
    // The payment without a currency is totalled apart, never guessed.
    assert_eq!(
        native.out,
        "type,period,currency,transactions,amount\n3,2020,,1,5\n3,2020,CNY,2,707\n"
    );
    assert!(
        native
            .err
            .contains("1 selected transactions declare no currency"),
        "{}",
        native.err
    );

    let rates = dir.join("rates.json");
    let converted = iati(&[
        "totals",
        text(&input),
        "--to",
        "USD",
        "--rates",
        text(&rates),
        "--format",
        "json",
    ]);
    assert_eq!(converted.code, 0, "{}", converted.err);
    let answer: serde_json::Value = serde_json::from_str(&converted.out).unwrap();
    assert_eq!(answer["rows"].as_array().unwrap().len(), 1);
    assert_eq!(answer["rows"][0]["amount"], "100");
    assert_eq!(answer["rows"][0]["transactions"], 1);
    assert_eq!(answer["selected"], 3);
    assert_eq!(answer["excluded"]["missing-currency"], 1);
    let excluded: u64 = answer["excluded"]
        .as_object()
        .unwrap()
        .values()
        .map(|n| n.as_u64().unwrap())
        .sum();
    assert_eq!(excluded, 2, "{}", converted.out);
    assert!(
        converted.err.contains("1 converted to USD"),
        "{}",
        converted.err
    );
    assert!(converted.err.contains("2 excluded"), "{}", converted.err);

    // The export keeps every row and records the same outcome for each.
    let out = tmp.path().join("data");
    let export = iati(&[
        "export",
        text(&input),
        "--out",
        text(&out),
        "--to",
        "USD",
        "--rates",
        text(&rates),
    ]);
    assert_eq!(export.code, 0, "{}", export.err);
    let stored = manifest(&out);
    assert_eq!(stored.summary.transactions, 3);
    assert_eq!(stored.summary.missing_currency, 1);
    assert_eq!(stored.summary.valuations.values().sum::<u64>(), 3);
    assert_eq!(stored.summary.valuations["converted"], 1);
    let transactions = batches(&file_of(&out, "transactions", "gaps"));
    assert_eq!(
        strings(&transactions[0], "currency"),
        [Some("CNY".into()), None, Some("CNY".into())]
    );

    // A strict run refuses the publication instead.
    let strict = iati(&["totals", text(&input), "--strict"]);
    assert_eq!(strict.code, 3, "{}", strict.err);
    assert!(strict.out.is_empty());

    // A pipeline can ask for a failing exit code. The answer is still printed in full.
    let native = iati(&[
        "totals",
        text(&input),
        "--format",
        "csv",
        "--require-complete",
    ]);
    assert_eq!(native.code, 5, "{}", native.err);
    assert!(native.out.ends_with("3,2020,CNY,2,707\n"), "{}", native.out);
    assert!(
        native
            .err
            .contains("incomplete: 1 selected transactions are outside the totals"),
        "{}",
        native.err
    );
    let converted = iati(&[
        "totals",
        text(&input),
        "--to",
        "USD",
        "--rates",
        text(&rates),
        "--require-complete",
    ]);
    assert_eq!(converted.code, 5, "{}", converted.err);
    assert!(
        converted.err.contains("incomplete: 2 selected"),
        "{}",
        converted.err
    );
    // A complete answer is unaffected.
    let whole = iati(&[
        "totals",
        text(&dir),
        "--to",
        "USD",
        "--rates",
        text(&rates),
        "--require-complete",
    ]);
    assert_eq!(whole.code, 0, "{}", whole.err);
}

#[test]
fn publications_absent_from_a_run_stay_until_pruned() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let out = tmp.path().join("data");
    assert_eq!(iati(&["export", text(&dir), "--out", text(&out)]).code, 0);
    let education = dir.join("education.xml");

    let one = iati(&["export", text(&education), "--out", text(&out)]);
    assert_eq!(one.code, 0, "{}", one.err);
    assert!(
        one.out
            .contains("0 written, 1 unchanged, 0 refused, 0 removed"),
        "{}",
        one.out
    );
    assert_eq!(manifest(&out).publications.len(), 4);

    let pruned = export(&education, &out, &["--prune"]);
    assert_eq!(pruned.code, 0, "{}", pruned.err);
    assert!(pruned.out.contains("3 removed"), "{}", pruned.out);
    let stored = manifest(&out);
    assert_eq!(stored.publications.len(), 1);
    assert_eq!(stored.summary.transactions, 2);
    assert!(
        tree(&out)
            .keys()
            .all(|p| p == "manifest.json" || p.contains("/education."))
    );
    assert_eq!(iati(&["verify", text(&out)]).code, 0);

    // A file the manifest does not list is no part of the dataset. No reader
    // that follows the manifest opens it, so the dataset still verifies, and the
    // file is reported. The next export removes it.
    let stray = out.join("data/transactions/stray.parquet");
    fs::write(&stray, b"x").unwrap();
    let noted = iati(&["verify", text(&out)]);
    assert_eq!(noted.code, 0, "{}", noted.err);
    assert!(
        noted.out.contains("1 file under data is not listed"),
        "{}",
        noted.out
    );
    let listing = iati(&["files", text(&out), "transactions"]);
    assert_eq!(listing.code, 0, "{}", listing.err);
    assert!(!listing.out.contains("stray"), "{}", listing.out);
    assert_eq!(export(&education, &out, &[]).code, 0);
    assert!(!stray.exists());
}

#[test]
fn settings_and_labels_are_part_of_the_dataset() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let out = tmp.path().join("data");
    let education = dir.join("education.xml");
    let labelled = iati(&[
        "export",
        text(&education),
        "--out",
        text(&out),
        "--snapshot",
        "2026-12-22",
        "--dataset",
        "demo",
    ]);
    assert_eq!(labelled.code, 0, "{}", labelled.err);
    let transactions = batches(&file_of(&out, "transactions", "demo"));
    assert_eq!(
        strings(&transactions[0], "snapshot")[0].as_deref(),
        Some("2026-12-22")
    );
    assert_eq!(
        strings(&transactions[0], "dataset")[0].as_deref(),
        Some("demo")
    );

    // Without a label the snapshot is the checksum of the publication, so a
    // changed setting rewrites every file instead of mixing two kinds of row.
    let relabelled = iati(&[
        "export",
        text(&education),
        "--out",
        text(&out),
        "--dataset",
        "demo",
    ]);
    assert_eq!(relabelled.code, 0, "{}", relabelled.err);
    assert!(
        relabelled.out.contains("1 written, 0 unchanged"),
        "{}",
        relabelled.out
    );
    let stored = manifest(&out);
    let transactions = batches(&file_of(&out, "transactions", "demo"));
    assert_eq!(
        strings(&transactions[0], "snapshot")[0].as_deref(),
        Some(stored.publications[0].source.sha256.as_str())
    );
}

fn status(out: &Path, dataset: &str) -> Status {
    manifest(out)
        .publications
        .iter()
        .find(|p| p.dataset == dataset)
        .expect("a listed publication")
        .status
}

#[test]
fn a_refused_publication_is_not_served_under_other_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (_, b) = two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let good = fs::read(&b).unwrap();

    // The publisher breaks b. Its last accepted rows stay and are marked stale.
    let bad = payment("2021-13-01", "2021-03-01", Some("EUR"), "9");
    fs::write(&b, publication(&[activity("XM-DEMO-B", Some("USD"), &bad)])).unwrap();
    let skip = |extra: &[&str]| {
        let mut arguments = vec![
            "export",
            text(&inputs),
            "--out",
            text(&out),
            "--skip-refused",
        ];
        arguments.extend(extra);
        iati(&arguments)
    };
    assert_eq!(skip(&[]).code, 3);
    assert_eq!(status(&out, "b"), Status::Stale);
    // The same bytes get the same answer, and the run changes nothing.
    let settled = tree(&out);
    let again = skip(&[]);
    assert_eq!(again.code, 3);
    assert!(again.out.contains("1 refused"), "{}", again.out);
    assert_eq!(tree(&out), settled);

    // Other settings rewrite every row. The stale rows were written under the old
    // settings, so they cannot stay. b has no rows until it is accepted again.
    let full = skip(&["--full"]);
    assert_eq!(full.code, 3, "{}", full.err);
    let stored = manifest(&out);
    let entry = stored
        .publications
        .iter()
        .find(|p| p.dataset == "b")
        .unwrap();
    assert_eq!(entry.status, Status::Rejected);
    assert!(entry.files.is_empty());
    // No reader is given a file of b. The old ones wait out their retention.
    assert!(active(&out).keys().all(|path| !path.contains("/b.")));
    assert!(tree(&out).keys().any(|path| path.contains("/b.")));
    assert_eq!(iati(&["verify", text(&out)]).code, 0);

    // The original bytes return. They are written under the new settings, never
    // matched to files that an earlier setting left behind.
    fs::write(&b, good).unwrap();
    let fixed = iati(&["export", text(&inputs), "--out", text(&out), "--full"]);
    assert_eq!(fixed.code, 0, "{}", fixed.err);
    assert!(
        fixed.out.contains("1 written, 1 unchanged"),
        "{}",
        fixed.out
    );
    assert_eq!(status(&out, "b"), Status::Current);
    let clean = tmp.path().join("clean");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&clean), "--full"]).code,
        0
    );
    assert_eq!(tree(&out), tree(&clean));
}

#[test]
fn other_settings_must_name_every_publication_or_prune() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let out = tmp.path().join("data");
    assert_eq!(iati(&["export", text(&dir), "--out", text(&out)]).code, 0);
    let before = tree(&out);
    let education = dir.join("education.xml");

    // Three publications are not named. Their rows follow the old settings, so they
    // can neither stay beside the new rows nor be removed without being asked.
    let refused = iati(&["export", text(&education), "--out", text(&out), "--full"]);
    assert_eq!(refused.code, 4, "{}", refused.err);
    assert!(refused.err.contains("--prune"), "{}", refused.err);
    assert!(
        refused.err.contains("3 of its publications"),
        "{}",
        refused.err
    );
    assert!(
        refused
            .err
            .contains("organisation, shared-countries, value-dates"),
        "{}",
        refused.err
    );
    assert_eq!(tree(&out), before, "a refused run changes nothing");
    assert!(!out.join(".staging").exists());

    let pruned = iati(&[
        "export",
        text(&education),
        "--out",
        text(&out),
        "--full",
        "--prune",
    ]);
    assert_eq!(pruned.code, 0, "{}", pruned.err);
    assert!(
        pruned
            .out
            .contains("1 written, 0 unchanged, 0 refused, 3 removed"),
        "{}",
        pruned.out
    );
    assert_eq!(iati(&["verify", text(&out)]).code, 0);

    // Naming them all is the other way through.
    assert_eq!(export(&dir, &out, &[]).code, 0);
    assert_eq!(tree(&out), before);
}

#[test]
fn a_manifest_cannot_point_outside_its_dataset() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (a, _) = two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let precious = tmp.path().join("precious.parquet");
    fs::write(&precious, b"not part of the dataset").unwrap();
    let honest = fs::read_to_string(out.join("manifest.json")).unwrap();
    let changed = payment("2020-02-01", "2020-02-01", None, "99");
    fs::write(
        &a,
        publication(&[activity("XM-DEMO-A", Some("USD"), &changed)]),
    )
    .unwrap();

    // A dataset can come from somewhere else. Its files are read by every engine
    // and unlisted ones are deleted, so a path the command did not write must
    // never be followed.
    let mine = format!("\"{}\"", listed(&out, "transactions", "a"));
    let other = format!("\"{}\"", listed(&out, "transactions", "b"));
    let prototype = r#""transactions/a.parquet""#;
    let cases = [
        (mine.as_str(), r#""../precious.parquet""#),
        (mine.as_str(), other.as_str()),
        // The layout of development builds, outside the data directory.
        (mine.as_str(), prototype),
        (r#""dataset": "a""#, r#""dataset": "../a""#),
        (r#""dataset": "a""#, r#""dataset": "B""#),
    ];
    for (from, to) in cases {
        assert!(honest.contains(from), "the manifest has {from}");
        // Every mention is changed, so the manifest agrees with itself.
        fs::write(out.join("manifest.json"), honest.replace(from, to)).unwrap();
        let files = tree(&out);
        for arguments in [
            vec!["export", text(&inputs), "--out", text(&out), "--prune"],
            vec!["verify", text(&out)],
            vec!["files", text(&out)],
            vec!["sql", text(&out)],
            vec!["sql", text(&out), "--dialect", "postgres"],
            vec!["rows", text(&out), "transactions"],
        ] {
            let run = iati(&arguments);
            assert_eq!(run.code, 4, "{to}: {}", run.err);
            assert!(
                run.err.contains("not a manifest this version wrote"),
                "{}",
                run.err
            );
            assert!(run.out.is_empty(), "{to}: {}", run.out);
        }
        assert_eq!(tree(&out), files, "{to}: nothing was written or removed");
        assert_eq!(fs::read(&precious).unwrap(), b"not part of the dataset");
    }
    // A file list that disagrees with the publications is refused as well: the
    // list is what a reader follows.
    let position = honest.find(&mine).unwrap();
    let tampered = format!(
        "{}\"../precious.parquet\"{}",
        &honest[..position],
        &honest[position + mine.len()..]
    );
    fs::write(out.join("manifest.json"), tampered).unwrap();
    for arguments in [
        vec!["verify", text(&out)],
        vec!["files", text(&out)],
        vec!["rows", text(&out), "transactions"],
    ] {
        let run = iati(&arguments);
        assert_eq!(run.code, 4, "{}", run.err);
        assert!(run.out.is_empty(), "{}", run.out);
    }

    fs::write(out.join("manifest.json"), honest).unwrap();
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
}

#[test]
fn an_interrupted_first_export_can_be_run_again() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    two_publications(&inputs);
    let clean = tmp.path().join("clean");
    assert_eq!(export(&inputs, &clean, &[]).code, 0);

    // What a first run leaves when it stops between storing its files and the
    // manifest: some files in place, a staging directory and no manifest.
    let out = tmp.path().join("data");
    assert_eq!(export(&inputs, &out, &[]).code, 0);
    fs::remove_file(out.join("manifest.json")).unwrap();
    fs::remove_dir_all(out.join("data/sectors")).unwrap();
    fs::create_dir_all(out.join(".staging/transactions")).unwrap();
    fs::write(out.join(".staging/transactions/a.parquet"), b"half").unwrap();
    fs::write(out.join("data/transactions/gone.parquet"), b"left behind").unwrap();
    // Without a manifest there is no dataset for any reader.
    for arguments in [
        vec!["verify", text(&out)],
        vec!["files", text(&out)],
        vec!["sql", text(&out)],
        vec!["rows", text(&out), "transactions"],
    ] {
        let run = iati(&arguments);
        assert_eq!(run.code, 4, "{arguments:?}: {}", run.err);
        assert!(run.out.is_empty(), "{arguments:?}");
    }

    let again = export(&inputs, &out, &[]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert!(again.out.contains("2 written"), "{}", again.out);
    assert_eq!(tree(&out), tree(&clean));
    assert_eq!(iati(&["verify", text(&out)]).code, 0);

    // Anything else in the directory still marks it as somebody's own.
    let mixed = tmp.path().join("mixed");
    fs::create_dir_all(mixed.join(".staging")).unwrap();
    fs::write(mixed.join("notes.txt"), b"mine").unwrap();
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&mixed)]).code,
        4
    );
    assert_eq!(fs::read(mixed.join("notes.txt")).unwrap(), b"mine");
    // So does a data directory without the mark of an unfinished export.
    let theirs = tmp.path().join("theirs");
    fs::create_dir_all(theirs.join("data/transactions")).unwrap();
    fs::write(theirs.join("data/transactions/mine.parquet"), b"mine").unwrap();
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&theirs)]).code,
        4
    );
    assert_eq!(
        fs::read(theirs.join("data/transactions/mine.parquet")).unwrap(),
        b"mine"
    );
}

#[test]
fn an_interrupted_update_leaves_the_previous_export_for_every_reader() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (a, _) = two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(export(&inputs, &out, &[]).code, 0);
    let committed = active(&out);
    let totals = summed(&out);

    let changed = payment("2020-02-01", "2020-02-01", None, "99");
    fs::write(
        &a,
        publication(&[activity("XM-DEMO-A", Some("USD"), &changed)]),
    )
    .unwrap();
    let clean = tmp.path().join("clean");
    assert_eq!(export(&inputs, &clean, &[]).code, 0);

    // What an update leaves when it stops after storing its files and before
    // replacing the manifest: the new files beside the old ones, a staging
    // directory with the draft, and the old manifest.
    for (path, bytes) in tree(&clean) {
        let place = out.join(&path);
        if path != "manifest.json" && !place.exists() {
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(place, bytes).unwrap();
        }
    }
    fs::create_dir_all(out.join(".staging")).unwrap();
    fs::copy(
        clean.join("manifest.json"),
        out.join(".staging/manifest.json"),
    )
    .unwrap();

    // Every reader still gets the previous export, whole and only once.
    assert_eq!(active(&out), committed);
    assert_eq!(summed(&out), totals);
    let verified = iati(&["verify", text(&out)]);
    assert_eq!(verified.code, 0, "{}", verified.err);
    assert!(verified.out.contains("interrupted"), "{}", verified.out);
    assert!(verified.out.contains("not listed"), "{}", verified.out);

    // The next run finishes the work. It may name any of the publications: no
    // stored file was changed, so there is nothing to check first.
    let finished = export(&a, &out, &[]);
    assert_eq!(finished.code, 0, "{}", finished.err);
    assert!(
        finished.out.contains("1 written, 0 unchanged"),
        "{}",
        finished.out
    );
    assert_eq!(tree(&out), tree(&clean));
    assert_eq!(summed(&out), recorded(&manifest(&out)));
}

#[test]
fn a_damaged_file_fails_verification_and_a_rebuild_replaces_it() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(export(&inputs, &out, &[]).code, 0);
    let clean = tree(&out);

    // The length still matches the manifest and the content does not.
    let kept = file_of(&out, "transactions", "b");
    let mut bytes = fs::read(&kept).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    fs::write(&kept, &bytes).unwrap();
    let broken = iati(&["verify", text(&out)]);
    assert_eq!(broken.code, 4, "{}", broken.out);
    assert!(broken.err.contains("checksum differs"), "{}", broken.err);
    assert!(broken.err.contains("/b."), "{}", broken.err);

    // An ordinary run trusts a stored file with the recorded length.
    let trusting = export(&inputs, &out, &[]);
    assert!(
        trusting.out.contains("0 written, 2 unchanged"),
        "{}",
        trusting.out
    );
    assert_eq!(iati(&["verify", text(&out)]).code, 4);

    // A rebuild reads every publication again. The damaged file does not hold
    // what its name says, so it is replaced. The sound ones stay as they are.
    let rebuilt = export(&inputs, &out, &["--rebuild"]);
    assert_eq!(rebuilt.code, 0, "{}", rebuilt.err);
    assert!(
        rebuilt.out.contains("2 written, 0 unchanged"),
        "{}",
        rebuilt.out
    );
    assert_eq!(tree(&out), clean);
    assert_eq!(iati(&["verify", text(&out)]).code, 0);

    // A missing file is noticed by an ordinary run, which writes it again.
    fs::remove_file(&kept).unwrap();
    assert_eq!(iati(&["verify", text(&out)]).code, 4);
    let restored = export(&inputs, &out, &[]);
    assert!(
        restored.out.contains("1 written, 1 unchanged"),
        "{}",
        restored.out
    );
    assert_eq!(tree(&out), clean);
}

#[test]
fn names_that_differ_only_in_case_cannot_share_a_dataset() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (a, _) = two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let before = tree(&out);

    // On a volume that ignores letter case, A.parquet and a.parquet are one file.
    let other = tmp.path().join("other");
    fs::create_dir_all(&other).unwrap();
    let upper = other.join("A.xml");
    fs::copy(&a, &upper).unwrap();
    let clash = iati(&["export", text(&upper), "--out", text(&out)]);
    assert_eq!(clash.code, 4, "{}", clash.err);
    assert!(clash.err.contains("letter case"), "{}", clash.err);
    assert_eq!(tree(&out), before);

    // The stored name can be given for a single file.
    let named = iati(&[
        "export",
        text(&upper),
        "--out",
        text(&out),
        "--dataset",
        "a",
    ]);
    assert_eq!(named.code, 0, "{}", named.err);
    assert_eq!(manifest(&out).publications.len(), 2);
}

#[test]
fn a_code_is_totalled_within_its_own_list() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    fs::create_dir_all(&inputs).unwrap();
    let pay = |amount: &str| payment("2020-02-01", "2020-02-01", None, amount);
    // Code 111 means one thing in the three-digit sector list and another in a
    // publisher's own list. The third activity lists one code twice.
    let activities = [
        activity(
            "XM-DEMO-DAC3",
            Some("USD"),
            &(r#"<sector vocabulary="2" code="111"/><recipient-region code="298"/>"#.to_owned()
                + &pay("10")),
        ),
        activity(
            "XM-DEMO-OWN",
            Some("USD"),
            &(r#"<sector vocabulary="99" code="111"/><recipient-region vocabulary="1" code="298"/>"#
                .to_owned()
                + &pay("7")),
        ),
        activity(
            "XM-DEMO-TWICE",
            Some("USD"),
            &(r#"<sector code="11110" percentage="50"/><sector code="11110" percentage="50"/><recipient-region vocabulary="2" code="298"/>"#
                .to_owned()
                + &pay("4")
                + &pay("2")),
        ),
    ];
    fs::write(inputs.join("lists.xml"), publication(&activities)).unwrap();
    let by = |dimension: &str, format: &str| {
        let run = iati(&[
            "totals",
            text(&inputs),
            "--by",
            dimension,
            "--period",
            "all",
            "--format",
            format,
        ]);
        assert_eq!(run.code, 0, "{}", run.err);
        run.out
    };

    assert_eq!(
        by("sector", "csv"),
        [
            "type,sector,vocabulary,basis,currency,transactions,amount\n",
            "3,111,2,,USD,1,10\n",
            "3,111,99,,USD,1,7\n",
            // Two payments, each with two parts under the one code.
            "3,11110,1,,USD,2,6\n",
        ]
        .concat()
    );
    // An absent region vocabulary is list 1, as the shares policy reads it.
    assert_eq!(
        by("recipient", "csv"),
        [
            "type,recipient,vocabulary,basis,currency,transactions,amount\n",
            "3,298,1,,USD,2,17\n",
            "3,298,2,,USD,2,6\n",
        ]
        .concat()
    );
    let json: serde_json::Value = serde_json::from_str(&by("sector", "json")).unwrap();
    let rows = json["rows"].as_array().expect("rows");
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1]["vocabulary"], "99");
    assert_eq!(rows[2]["transactions"], 2);
    let table = by("sector", "table");
    assert!(
        table.lines().next().unwrap().contains("vocabulary"),
        "{table}"
    );

    // The files agree: the same grouping over the exported table.
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let sectors = batches(&file_of(&out, "sectors", "lists"));
    let mut parts: Vec<_> = sectors
        .iter()
        .flat_map(|batch| {
            strings(batch, "vocabulary")
                .into_iter()
                .zip(strings(batch, "code"))
                .zip(amounts(batch, "amount"))
        })
        .collect();
    parts.sort();
    let list = |vocabulary: &str, code: &str, units: i128| {
        (
            (Some(vocabulary.to_owned()), Some(code.to_owned())),
            units * UNIT,
        )
    };
    assert_eq!(
        parts,
        [
            // The files keep the vocabulary as published: none for 11110.
            ((None, Some("11110".to_owned())), UNIT),
            ((None, Some("11110".to_owned())), UNIT),
            ((None, Some("11110".to_owned())), 2 * UNIT),
            ((None, Some("11110".to_owned())), 2 * UNIT),
            list("2", "111", 10),
            list("99", "111", 7),
        ]
    );
}

#[cfg(unix)]
#[test]
fn an_input_that_cannot_be_read_is_a_failure_not_a_refusal() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    two_publications(&inputs);
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let before = tree(&out);
    // A link whose target is gone: the name is listed and the bytes cannot be read.
    std::os::unix::fs::symlink(tmp.path().join("missing.xml"), inputs.join("c.xml")).unwrap();

    // Nothing is known about c, so no verdict is stored and nothing is skipped.
    for extra in [&[][..], &["--skip-refused"][..]] {
        let export = iati(&[&["export", text(&inputs), "--out", text(&out)][..], extra].concat());
        assert_eq!(export.code, 1, "{}", export.err);
        assert!(export.err.contains("c.xml: cannot read"), "{}", export.err);
        assert_eq!(tree(&out), before);
        assert!(!out.join(".staging").exists());
        let totals = iati(&[&["totals", text(&inputs)][..], extra].concat());
        assert_eq!(totals.code, 1, "{}", totals.err);
        assert!(totals.out.is_empty(), "{}", totals.out);
        assert!(
            totals.err.contains("could not be read") && totals.err.contains("c.xml"),
            "{}",
            totals.err
        );
    }
}

#[test]
fn usage_errors_exit_with_two() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let education = dir.join("education.xml");
    let missing = tmp.path().join("missing.xml");
    let rates = dir.join("rates.json");
    let cases: [&[&str]; 7] = [
        &["totals"],
        &["totals", text(&missing)],
        &["totals", text(&education), "--to", "USD"],
        &[
            "totals",
            text(&education),
            "--to",
            "US1",
            "--rates",
            text(&rates),
        ],
        &["totals", text(&education), "--tolerance", "lots"],
        &["export", text(&education)],
        &[
            "export",
            text(&dir),
            "--out",
            text(&missing),
            "--dataset",
            "one",
        ],
    ];
    for args in cases {
        let run = iati(args);
        assert_eq!(run.code, 2, "{args:?}: {}", run.err);
        assert!(run.out.is_empty(), "{args:?}");
        assert!(!run.err.is_empty(), "{args:?}");
    }
    assert!(!missing.exists());
}

#[test]
fn real_world_blemishes_are_reported_without_losing_the_publication() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    fs::create_dir_all(&inputs).unwrap();
    // Floating point noise, a sector without a code and a budget that ends before
    // it starts all occur in published data. None of them changes a payment.
    let body = [
        r#"<recipient-country code="KE"/><sector vocabulary="1" percentage="100"/>"#.to_owned(),
        r#"<budget><period-start iso-date="2021-01-01"/><period-end iso-date="2020-01-01"/><value value-date="2021-01-01">5</value></budget>"#.to_owned(),
        payment("2020-05-01", "2020-05-01", None, "41.04525792497902"),
        payment("2020-05-01", "2020-05-01", None, "58.95474207502098"),
    ]
    .concat();
    fs::write(
        inputs.join("noisy.xml"),
        publication(&[activity("XM-DEMO-NOISY", Some("USD"), &body)]),
    )
    .unwrap();
    // A collection without activities is an empty publication.
    fs::write(
        inputs.join("none.xml"),
        "<iati-activities version=\"2.03\">\n</iati-activities>\n",
    )
    .unwrap();

    let run = iati(&["totals", text(&inputs), "--by", "sector", "--format", "csv"]);
    assert_eq!(run.code, 0, "{}", run.err);
    // 41.045257924979 + 58.954742075021 after rounding half to even.
    assert_eq!(
        run.out,
        "type,period,sector,vocabulary,basis,currency,transactions,amount\n3,2020,,,unresolved,USD,2,100\n"
    );
    assert!(
        run.err
            .contains("2 amounts were published with more than twelve decimal places"),
        "{}",
        run.err
    );
    assert!(run.err.contains("in 2 publications"), "{}", run.err);

    let out = tmp.path().join("data");
    let export = iati(&["export", text(&inputs), "--out", text(&out)]);
    assert_eq!(export.code, 0, "{}", export.err);
    let stored = manifest(&out);
    assert!(stored.complete);
    assert_eq!(stored.summary.rounded_amounts, 2);
    assert_eq!(stored.summary.sectors["unresolved"], 2);
    assert_eq!(stored.summary.recipients["activity"], 2);
    let empty = stored
        .publications
        .iter()
        .find(|p| p.dataset == "none")
        .unwrap();
    assert_eq!(
        (empty.status, empty.activities, empty.files.len()),
        (Status::Current, 0, 0)
    );
    let transactions = batches(&file_of(&out, "transactions", "noisy"));
    assert_eq!(
        strings(&transactions[0], "exact_amount"),
        [
            Some("41.04525792497902".into()),
            Some("58.95474207502098".into())
        ]
    );
    let sectors = batches(&file_of(&out, "sectors", "noisy"));
    assert_eq!(
        strings(&sectors[0], "reason"),
        [
            Some("a classification has no code".into()),
            Some("a classification has no code".into())
        ]
    );

    // A strict run refuses each of them, and an empty file is never a publication.
    let strict = iati(&["totals", text(&inputs), "--strict", "--skip-refused"]);
    assert_eq!(strict.code, 3);
    assert!(strict.err.contains("refused noisy.xml"), "{}", strict.err);
    assert!(strict.err.contains("refused none.xml"), "{}", strict.err);
    fs::write(inputs.join("none.xml"), "").unwrap();
    let blank = iati(&["totals", text(&inputs), "--skip-refused"]);
    assert_eq!(blank.code, 3);
    assert!(blank.err.contains("refused none.xml"), "{}", blank.err);
}

#[test]
fn the_dataset_guide_lists_the_tables_the_command_writes() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    if !docs.is_dir() {
        return; // A packaged copy of this crate. The guide is checked in the repository.
    }
    let guide = docs.join("dataset.md");
    let page = fs::read_to_string(&guide).expect("docs/dataset.md");
    let (_, rest) = page
        .split_once("<!-- iati:schema -->\n")
        .expect("an opening marker");
    let (documented, _) = rest
        .split_once("<!-- /iati:schema -->")
        .expect("a closing marker");
    let run = iati(&["schema", "--markdown"]);
    assert_eq!(run.code, 0, "{}", run.err);
    assert_eq!(
        documented, run.out,
        "Replace the marked section of docs/dataset.md with the output of `iati schema --markdown`"
    );
}
