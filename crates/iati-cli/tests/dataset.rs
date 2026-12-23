// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! The dataset format: immutable files, one manifest as the only pointer,
//! retention for readers of an earlier manifest, and what a changed policy or a
//! changed build must read again.
mod common;
use common::*;
use std::sync::atomic::{AtomicBool, Ordering};

fn change(path: &Path, id: &str, amount: &str) {
    let paid = payment("2020-02-01", "2020-02-01", None, amount);
    fs::write(path, publication(&[activity(id, Some("USD"), &paid)])).expect("a publication");
}

#[test]
fn a_file_stays_for_readers_of_the_previous_manifest_until_its_time_is_up() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (a, _) = two_publications(&inputs);
    let out = tmp.path().join("data");
    let run = |extra: &[&str]| {
        let mut arguments = vec!["export", text(&inputs), "--out", text(&out)];
        arguments.extend(extra);
        let run = iati(&arguments);
        assert_eq!(run.code, 0, "{}", run.err);
        run
    };
    let started = now();
    run(&[]);
    let first = active(&out);
    assert_eq!(journal(&out), None);

    change(&a, "XM-DEMO-A", "99");
    let update = run(&[]);
    let second = active(&out);
    // A reader that took its file list from the first manifest finds every file
    // of that export, unchanged, after the dataset has moved on.
    for (path, bytes) in &first {
        if path != "manifest.json" {
            assert_eq!(&fs::read(out.join(path)).unwrap(), bytes, "{path}");
        }
    }
    // The journal names exactly the files the new manifest no longer lists.
    let retired: Vec<String> = first
        .keys()
        .filter(|path| !second.contains_key(*path))
        .cloned()
        .collect();
    assert!(!retired.is_empty());
    assert!(
        retired.iter().all(|path| path.contains("/a.")),
        "{retired:?}"
    );
    let recorded_now = journal(&out).expect("a journal");
    assert_eq!(
        recorded_now
            .iter()
            .map(|(path, _)| path.clone())
            .collect::<Vec<_>>(),
        retired
    );
    assert!(
        recorded_now
            .iter()
            .all(|(_, time)| (started..=now()).contains(time))
    );
    assert!(
        update
            .out
            .contains(&format!("{} files of earlier exports stay", retired.len())),
        "{}",
        update.out
    );
    // No reader that follows the manifest is given them.
    let listing = iati(&["files", text(&out)]);
    assert!(retired.iter().all(|path| {
        let name = path.rsplit('/').next().unwrap();
        !listing.out.contains(name)
    }));
    assert_eq!(summed(&out), recorded(&manifest(&out)));
    let verified = iati(&["verify", text(&out)]);
    assert_eq!(verified.code, 0, "{}", verified.err);
    assert!(
        verified.out.contains("kept for readers"),
        "{}",
        verified.out
    );

    // A run inside the retention time keeps the files, and keeps the time they
    // were retired: running often must not postpone their removal for ever.
    let earlier: Vec<_> = retired
        .iter()
        .map(|path| (path.clone(), now() - 600))
        .collect();
    set_journal(&out, &earlier);
    run(&[]);
    assert_eq!(journal(&out).as_ref(), Some(&earlier));
    assert!(retired.iter().all(|path| out.join(path).exists()));

    // A time in the future is no licence to delete, and no reason to keep a
    // file for ever. It counts as now.
    let ahead: Vec<_> = retired
        .iter()
        .map(|path| (path.clone(), now() + 1_000_000))
        .collect();
    set_journal(&out, &ahead);
    run(&[]);
    let clamped = journal(&out).expect("a journal");
    assert!(clamped.iter().all(|(_, time)| *time <= now()));
    assert!(retired.iter().all(|path| out.join(path).exists()));

    // A journal can name anything. Only files found under the dataset's own
    // tables are ever removed.
    let precious = tmp.path().join("precious.parquet");
    fs::write(&precious, b"not part of the dataset").unwrap();
    let mut old: Vec<_> = retired
        .iter()
        .map(|path| (path.clone(), now() - 7200))
        .collect();
    old.push(("../precious.parquet".to_owned(), 0));
    old.push((precious.to_str().unwrap().to_owned(), 0));
    set_journal(&out, &old);
    // Once the retention time has passed, the next export removes them.
    let tidy = run(&[]);
    assert!(!tidy.out.contains("earlier exports"), "{}", tidy.out);
    assert!(retired.iter().all(|path| !out.join(path).exists()));
    assert_eq!(journal(&out), None);
    assert_eq!(fs::read(&precious).unwrap(), b"not part of the dataset");
    assert_eq!(active(&out), second);
    let clean = tmp.path().join("clean");
    assert_eq!(export(&inputs, &clean, &[]).code, 0);
    assert_eq!(tree(&out), tree(&clean));
    assert!(!iati(&["verify", text(&out)]).out.contains("note:"));
}

#[test]
fn a_file_that_is_listed_again_is_no_longer_retired() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (a, _) = two_publications(&inputs);
    let original = fs::read(&a).unwrap();
    let out = tmp.path().join("data");
    let run = || {
        let run = iati(&["export", text(&inputs), "--out", text(&out)]);
        assert_eq!(run.code, 0, "{}", run.err);
    };
    run();
    let first = active(&out);
    change(&a, "XM-DEMO-A", "99");
    run();
    let second = active(&out);

    // The publisher takes the change back. The same rows have the same names,
    // so the first files are listed again and the dataset is the first export.
    fs::write(&a, original).unwrap();
    run();
    assert_eq!(active(&out), first);
    let retired: Vec<String> = journal(&out)
        .expect("a journal")
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    let expected: Vec<String> = second
        .keys()
        .filter(|path| !first.contains_key(*path))
        .cloned()
        .collect();
    assert_eq!(retired, expected);

    // When the time is up only the files of the withdrawn change go.
    let old: Vec<_> = retired.iter().map(|path| (path.clone(), 0)).collect();
    set_journal(&out, &old);
    run();
    assert_eq!(active(&out), first);
    assert_eq!(tree(&out), first);
    assert_eq!(iati(&["verify", text(&out)]).code, 0);
}

#[test]
fn readers_see_one_whole_export_while_others_replace_it() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (a, _) = two_publications(&inputs);
    let extra = inputs.join("c.xml");
    let out = tmp.path().join("data");
    assert_eq!(
        iati(&["export", text(&inputs), "--out", text(&out)]).code,
        0
    );
    let stop = AtomicBool::new(false);
    let read = |seen: &mut std::collections::BTreeSet<String>, pause: u64| {
        // What any engine does: one reading of the manifest, then every file it lists.
        let active = match dataset::Active::open(&out, None) {
            Ok(active) => active,
            // Windows can refuse to open the manifest in the instant it is replaced.
            Err(_) if cfg!(windows) => return false,
            Err(error) => panic!("the manifest could not be read: {error}"),
        };
        // A slow reader: the dataset is replaced, perhaps more than once, between
        // its reading of the manifest and its opening of the files.
        std::thread::sleep(std::time::Duration::from_millis(pause));
        let mut totals = BTreeMap::new();
        let mut rows = 0;
        for path in active.files("transactions").unwrap() {
            for batch in batches(&path) {
                let (codes, currencies) =
                    (strings(&batch, "type_code"), strings(&batch, "currency"));
                for ((code, currency), amount) in codes
                    .into_iter()
                    .zip(currencies)
                    .zip(amounts(&batch, "amount"))
                {
                    let slot: &mut (u64, i128) =
                        totals.entry((code.unwrap(), currency)).or_default();
                    slot.0 += 1;
                    slot.1 += amount;
                    rows += 1;
                }
            }
        }
        // Every amount of that export once, and nothing from any other.
        assert_eq!(totals, recorded(&active.manifest));
        assert_eq!(rows, active.manifest.tables["transactions"].rows);
        seen.insert(active.sha256);
        true
    };
    std::thread::scope(|scope| {
        let (read, stop) = (&read, &stop);
        let readers: Vec<_> = [0, 15, 40, 90]
            .into_iter()
            .map(|pause| {
                scope.spawn(move || {
                    let mut seen = std::collections::BTreeSet::new();
                    let mut reads = 0u32;
                    while !stop.load(Ordering::Relaxed) {
                        reads += u32::from(read(&mut seen, pause));
                    }
                    (reads, seen.len())
                })
            })
            .collect();
        // Meanwhile the dataset is replaced again and again: one publication
        // changes every time, and another comes and goes.
        for round in 0..24u32 {
            change(&a, "XM-DEMO-A", &format!("{}.25", round % 5 + 1));
            if round % 4 == 1 {
                change(&extra, "XM-DEMO-C", "1000");
            } else if round % 4 == 3 {
                fs::remove_file(&extra).unwrap();
            }
            let run = iati(&["export", text(&inputs), "--out", text(&out), "--prune"]);
            assert_eq!(run.code, 0, "round {round}: {}", run.err);
        }
        stop.store(true, Ordering::Relaxed);
        let mut generations = 0;
        for reader in readers {
            let (reads, seen) = reader.join().expect("a reader that found every file");
            assert!(reads > 0);
            generations = generations.max(seen);
        }
        // The readers were reading while the dataset changed under them.
        assert!(generations > 1, "{generations}");
    });
    assert_eq!(iati(&["verify", text(&out)]).code, 0);
    assert_eq!(summed(&out), recorded(&manifest(&out)));
}

#[test]
fn a_changed_policy_or_build_reads_a_refused_publication_again() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let (_, b) = two_publications(&inputs);
    let out = tmp.path().join("data");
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
    let run = |extra: &[&str]| {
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
    let refusal = |out: &Path| {
        let stored = manifest(out);
        let b = stored
            .publications
            .iter()
            .find(|p| p.dataset == "b")
            .unwrap();
        b.refused.as_ref().map(|r| r.error.clone())
    };
    assert_eq!(run(&[]).code, 3);
    let honest = refusal(&out).expect("b is refused");
    assert!(honest.contains("XM-DEMO-C"), "{honest}");

    // The same bytes, the same settings and the same build: the stored verdict
    // stands and the publication is not read again. A verdict planted in the
    // manifest shows it.
    let path = out.join("manifest.json");
    let text_of = fs::read_to_string(&path).unwrap();
    let planted = text_of.replace(
        &serde_json::to_string(&honest).unwrap(),
        "\"an earlier verdict\"",
    );
    assert_ne!(planted, text_of);
    fs::write(&path, &planted).unwrap();
    assert_eq!(run(&[]).code, 3);
    assert_eq!(refusal(&out).as_deref(), Some("an earlier verdict"));

    // Another build wrote the dataset: its reader may have been wrong, or right
    // for reasons that no longer hold. Every publication is read again, and the
    // verdict is this build's own.
    let build = format!("\"build\": \"{}\"", iati_cli::BUILD);
    assert!(planted.contains(&build), "{planted}");
    let other = planted.replace(&build, "\"build\": \"source:0000000000000000\"");
    fs::write(&path, other).unwrap();
    let reread = run(&[]);
    assert_eq!(reread.code, 3, "{}", reread.err);
    assert!(
        reread.out.contains("1 written, 0 unchanged, 1 refused"),
        "{}",
        reread.out
    );
    assert_eq!(refusal(&out), Some(honest.clone()));
    assert_eq!(manifest(&out).generator.build, iati_cli::BUILD);

    // A changed policy does the same. Under this one the faulty record is left
    // out, counted, and the rest of the publication is accepted.
    fs::write(&path, &planted).unwrap();
    let recovered = run(&["--skip-invalid-records"]);
    assert_eq!(recovered.code, 3, "{}", recovered.err);
    assert!(
        recovered.out.contains("2 written, 0 unchanged, 0 refused"),
        "{}",
        recovered.out
    );
    assert_eq!(refusal(&out), None);

    // A partial run cannot leave rows of one build or policy beside another's.
    fs::write(
        &path,
        planted.replace(&build, "\"build\": \"source:0000000000000000\""),
    )
    .unwrap();
    let before = tree(&out);
    let partial = iati(&["export", text(&b), "--out", text(&out), "--skip-refused"]);
    assert_eq!(partial.code, 4, "{}", partial.err);
    assert!(partial.err.contains("another build"), "{}", partial.err);
    assert!(partial.err.contains("--prune"), "{}", partial.err);
    assert_eq!(tree(&out), before);
}

fn three_records(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join("mixed.xml");
    let good = |amount: &str| payment("2021-03-01", "2021-03-01", None, amount);
    let bad = payment("2021-13-01", "2021-03-01", None, "1000");
    fs::write(
        &path,
        publication(&[
            activity("XM-DEMO-1", Some("USD"), &good("10")),
            activity("XM-DEMO-2", Some("USD"), &bad),
            activity("XM-DEMO-3", Some("USD"), &(good("5") + &good("-2"))),
        ]),
    )
    .unwrap();
    path
}

#[test]
fn an_invalid_record_is_left_out_only_when_asked_and_always_counted() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    let mixed = three_records(&inputs);

    // By default one record that cannot be accepted refuses its publication.
    let strict = iati(&["totals", text(&mixed), "--format", "csv"]);
    assert_eq!(strict.code, 3, "{}", strict.err);
    assert!(strict.out.is_empty());
    assert!(strict.err.contains("XM-DEMO-2"), "{}", strict.err);

    // Asked to, the command leaves that record out. The answer says so in every
    // form, and the exit code is not that of a complete answer.
    let run = iati(&[
        "totals",
        text(&mixed),
        "--skip-invalid-records",
        "--format",
        "csv",
    ]);
    assert_eq!(run.code, 3, "{}", run.err);
    // 10 + 5 - 2. The 1000 of the faulty record is in no total.
    assert_eq!(
        run.out,
        "type,period,currency,transactions,amount\n3,2021,USD,3,13\n"
    );
    assert!(
        run.err.contains("omitted mixed.xml record 2 (XM-DEMO-2):"),
        "{}",
        run.err
    );
    assert!(
        run.err
            .contains("incomplete: 1 records could not be accepted and are left out of the totals"),
        "{}",
        run.err
    );
    assert!(
        run.err.contains("from 2 activities in 1 publications"),
        "{}",
        run.err
    );
    let json = iati(&[
        "totals",
        text(&mixed),
        "--skip-invalid-records",
        "--format",
        "json",
    ]);
    let answer: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(answer["omitted_records"], 1);
    assert_eq!(answer["omitted"][0]["publication"], "mixed.xml");
    assert_eq!(answer["omitted"][0]["ordinal"], 2);
    assert_eq!(answer["omitted"][0]["identifier"], "XM-DEMO-2");
    assert!(
        answer["omitted"][0]["error"]
            .as_str()
            .unwrap()
            .contains("date"),
        "{answer}"
    );
    assert_eq!(answer["rows"][0]["amount"], "13");

    // The export marks the dataset incomplete and keeps the reason.
    let out = tmp.path().join("data");
    let exported = export(&inputs, &out, &["--skip-invalid-records"]);
    assert_eq!(exported.code, 3, "{}", exported.err);
    assert!(exported.out.contains("1 written"), "{}", exported.out);
    assert!(
        exported.out.contains("1 omitted records"),
        "{}",
        exported.out
    );
    assert!(
        exported.err.contains("omitted mixed.xml record 2"),
        "{}",
        exported.err
    );
    let stored = manifest(&out);
    assert!(!stored.complete);
    assert!(stored.settings.omit_invalid_records);
    assert_eq!(
        (stored.summary.omitted_records, stored.summary.incomplete),
        (1, 1)
    );
    assert_eq!(
        (
            stored.summary.current,
            stored.summary.stale,
            stored.summary.rejected
        ),
        (1, 0, 0)
    );
    let entry = &stored.publications[0];
    assert_eq!((entry.activities, entry.omitted_records), (2, 1));
    assert_eq!(entry.omitted.len(), 1);
    assert_eq!(entry.omitted[0].ordinal, 2);
    assert_eq!(entry.omitted[0].identifier.as_deref(), Some("XM-DEMO-2"));
    assert_eq!(
        stored.totals[0].amount, "13",
        "the amount of the omitted record is in no total"
    );
    // An ordinal is the position of the record in the file, so it still finds it.
    let activities = batches(&file_of(&out, "activities", "mixed"));
    assert_eq!(numbers(&activities[0], "activity_ordinal"), [1, 3]);
    let verified = iati(&["verify", text(&out)]);
    assert_eq!(verified.code, 0, "{}", verified.err);
    assert!(
        verified.out.contains("incomplete") && verified.out.contains("1 omitted records"),
        "{}",
        verified.out
    );
    // The same input and settings again: nothing to do, and still incomplete.
    let again = export(&inputs, &out, &["--skip-invalid-records"]);
    assert_eq!(again.code, 3);
    assert!(
        again.out.contains("0 written, 1 unchanged"),
        "{}",
        again.out
    );

    // Without the option the publication is refused again. Its rows were
    // written under the other policy, so they do not stay as stale rows.
    let back = export(&inputs, &out, &["--skip-refused"]);
    assert_eq!(back.code, 3);
    let stored = manifest(&out);
    assert_eq!(stored.publications[0].status, Status::Rejected);
    assert!(stored.publications[0].files.is_empty());
    assert!(!stored.settings.omit_invalid_records);

    // A document that is not well formed is never read in part, whatever is asked.
    let whole = fs::read_to_string(&mixed).unwrap();
    fs::write(&mixed, &whole[..whole.len() - 30]).unwrap();
    for arguments in [
        vec!["totals", text(&mixed), "--skip-invalid-records"],
        vec![
            "export",
            text(&mixed),
            "--out",
            text(&tmp.path().join("cut")),
            "--skip-invalid-records",
        ],
    ] {
        let cut = iati(&arguments);
        assert_eq!(cut.code, 3, "{}", cut.err);
        assert!(cut.out.is_empty(), "{}", cut.out);
        assert!(cut.err.contains("refused"), "{}", cut.err);
    }
    assert!(!tmp.path().join("cut").exists());
}

#[test]
fn white_space_around_a_code_is_shown_counted_and_read_as_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let inputs = tmp.path().join("in");
    fs::create_dir_all(&inputs).unwrap();
    let pay = |code: &str, amount: &str| {
        format!(
            r#"<transaction><transaction-type code="{code}"/><transaction-date iso-date="2020-02-01"/><value value-date="2020-02-01">{amount}</value></transaction>"#
        )
    };
    let body = r#"<sector vocabulary="1 " code=" 11110"/>"#.to_owned()
        + &pay("3", "10")
        + &pay("3 ", "5")
        + &pay(" 3", "2")
        + &pay("4", "1");
    let padded = inputs.join("padded.xml");
    fs::write(
        &padded,
        publication(&[activity("XM-DEMO-P", Some("USD"), &body)]),
    )
    .unwrap();
    let totals = |extra: &[&str]| {
        let mut arguments = vec!["totals", text(&padded), "--period", "all"];
        arguments.extend(extra);
        let run = iati(&arguments);
        assert_eq!(run.code, 0, "{}", run.err);
        run
    };

    // As published, each spelling is its own code. Nothing is merged unasked,
    // and the white space can be seen in every form of the answer.
    let published = totals(&["--format", "csv"]);
    assert_eq!(
        published.out,
        "type,currency,transactions,amount\n3,USD,1,10\n4,USD,1,1\n\" 3\",USD,1,2\n\"3 \",USD,1,5\n"
    );
    assert!(
        published
            .err
            .contains("2 transaction type codes are published with white space around them and are read as published"),
        "{}",
        published.err
    );
    assert!(
        published.err.contains("--codes trimmed"),
        "{}",
        published.err
    );
    assert!(
        published
            .err
            .contains("1 sector or recipient codes or vocabularies are published with white space"),
        "{}",
        published.err
    );
    let table = totals(&[]);
    assert!(table.out.contains("\"3 \""), "{}", table.out);
    assert!(table.out.contains("\" 3\""), "{}", table.out);
    let only = totals(&["--type", "3", "--format", "csv"]);
    assert_eq!(only.out, "type,currency,transactions,amount\n3,USD,1,10\n");

    // Trimmed, the three spellings are one code. The count of affected
    // transactions is the same, so the difference between the answers is
    // accounted for: 17 = 10 + 5 + 2.
    let trimmed = totals(&["--codes", "trimmed", "--format", "json"]);
    let answer: serde_json::Value = serde_json::from_str(&trimmed.out).unwrap();
    assert_eq!(answer["codes"], "trimmed");
    assert_eq!(answer["padded_type_codes"], 2);
    assert_eq!(answer["padded_classifications"], 1);
    let rows = answer["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (
            &rows[0]["type_code"],
            &rows[0]["transactions"],
            &rows[0]["amount"]
        ),
        (&"3".into(), &3.into(), &"17".into())
    );
    assert!(
        trimmed
            .err
            .contains("and were read without it (--codes trimmed)"),
        "{}",
        trimmed.err
    );
    let json = totals(&["--format", "json"]);
    let answer: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(answer["codes"], "as-published");
    assert_eq!(answer["padded_type_codes"], 2);
    assert_eq!(answer["rows"].as_array().unwrap().len(), 4);

    // A padded sector code is no code of the list, so the amount is unresolved
    // as published and attributed once trimmed.
    let sectors = |codes: &str| {
        totals(&[
            "--by", "sector", "--type", "4", "--codes", codes, "--format", "csv",
        ])
        .out
    };
    assert_eq!(
        sectors("as-published"),
        "type,sector,vocabulary,basis,currency,transactions,amount\n4,\" 11110\",\"1 \",,USD,1,1\n"
    );
    assert_eq!(
        sectors("trimmed"),
        "type,sector,vocabulary,basis,currency,transactions,amount\n4,11110,1,,USD,1,1\n"
    );

    // The dataset stores the codes under the policy of its export and keeps the
    // published text wherever trimming changed it.
    let out = tmp.path().join("data");
    let exported = export(&inputs, &out, &[]);
    assert_eq!(exported.code, 0, "{}", exported.err);
    assert!(
        exported
            .err
            .contains("2 transaction type codes are published with white space"),
        "{}",
        exported.err
    );
    let stored = manifest(&out);
    assert_eq!(stored.settings.codes, "as-published");
    assert_eq!(
        (
            stored.summary.padded_type_codes,
            stored.summary.padded_classifications
        ),
        (2, 1)
    );
    let transactions = batches(&file_of(&out, "transactions", "padded"));
    let text_of = |values: &[Option<&str>]| -> Vec<Option<String>> {
        values.iter().map(|v| v.map(str::to_owned)).collect()
    };
    assert_eq!(
        strings(&transactions[0], "type_code"),
        text_of(&[Some("3"), Some("3 "), Some(" 3"), Some("4")])
    );
    assert_eq!(
        strings(&transactions[0], "published_type_code"),
        text_of(&[None, None, None, None])
    );
    assert_eq!(stored.totals.len(), 4);

    // Another policy is another setting: every row is written again.
    let exported = export(&inputs, &out, &["--codes", "trimmed"]);
    assert_eq!(exported.code, 0, "{}", exported.err);
    assert!(
        exported.out.contains("1 written, 0 unchanged"),
        "{}",
        exported.out
    );
    let stored = manifest(&out);
    assert_eq!(stored.settings.codes, "trimmed");
    assert_eq!(stored.summary.padded_type_codes, 2);
    let transactions = batches(&file_of(&out, "transactions", "padded"));
    assert_eq!(
        strings(&transactions[0], "type_code"),
        text_of(&[Some("3"), Some("3"), Some("3"), Some("4")])
    );
    assert_eq!(
        strings(&transactions[0], "published_type_code"),
        text_of(&[None, Some("3 "), Some(" 3"), None])
    );
    let totals_stored: Vec<_> = stored
        .totals
        .iter()
        .map(|t| (t.type_code.as_str(), t.transactions, t.amount.as_str()))
        .collect();
    assert_eq!(totals_stored, [("3", 3, "17"), ("4", 1, "1")]);

    // A strict reading refuses a padded code under either policy.
    for codes in ["as-published", "trimmed"] {
        let strict = iati(&["totals", text(&padded), "--strict", "--codes", codes]);
        assert_eq!(strict.code, 3, "{}", strict.err);
        assert!(strict.out.is_empty());
    }
}

#[test]
fn utf_16_publications_give_the_answers_of_their_utf_8_form() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = sample_dir(tmp.path());
    let utf8 = fs::read_to_string(dir.join("shared-countries.xml")).unwrap();
    let answer = |path: &Path| {
        let run = iati(&["totals", text(path), "--by", "recipient", "--format", "csv"]);
        assert_eq!(run.code, 0, "{}: {}", path.display(), run.err);
        run.out
    };
    let expected = answer(&dir.join("shared-countries.xml"));
    assert!(expected.lines().count() > 3, "{expected}");

    // The declaration names the encoding of the bytes that follow it.
    let declared = if utf8.contains("encoding=\"UTF-8\"") {
        utf8.replace("encoding=\"UTF-8\"", "encoding=\"UTF-16\"")
    } else {
        utf8.clone()
    };
    let inputs = tmp.path().join("in");
    fs::create_dir_all(&inputs).unwrap();
    let units: Vec<u16> = declared.encode_utf16().collect();
    let little: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain(units.iter().flat_map(|unit| unit.to_le_bytes()))
        .collect();
    let big: Vec<u8> = [0xfe, 0xff]
        .into_iter()
        .chain(units.iter().flat_map(|unit| unit.to_be_bytes()))
        .collect();
    for (name, bytes) in [("little.xml", &little), ("big.xml", &big)] {
        let path = inputs.join(name);
        fs::write(&path, bytes).unwrap();
        assert_eq!(answer(&path), expected, "{name}");
    }
    // Both export, and the rows are those of the UTF-8 file.
    let out = tmp.path().join("data");
    let exported = export(&inputs, &out, &[]);
    assert_eq!(exported.code, 0, "{}", exported.err);
    let reference = tmp.path().join("reference");
    assert_eq!(
        export(&dir.join("shared-countries.xml"), &reference, &[]).code,
        0
    );
    let of = |out: &Path, dataset: &str| {
        let batches = batches(&file_of(out, "transactions", dataset));
        (
            strings(&batches[0], "activity_id"),
            amounts(&batches[0], "amount"),
            strings(&batches[0], "currency"),
        )
    };
    assert_eq!(of(&out, "little"), of(&reference, "shared-countries"));
    assert_eq!(of(&out, "big"), of(&reference, "shared-countries"));

    // Bytes that are not UTF-16 are refused by name and never guessed at.
    let cut = inputs.join("cut.xml");
    fs::write(&cut, &little[..little.len() - 1]).unwrap();
    let refused = iati(&["totals", text(&cut)]);
    assert_eq!(refused.code, 3, "{}", refused.err);
    assert!(refused.err.contains("UTF-16"), "{}", refused.err);
    let unmarked = inputs.join("unmarked.xml");
    fs::write(&unmarked, &little[2..]).unwrap();
    let refused = iati(&["totals", text(&unmarked)]);
    assert_eq!(refused.code, 3, "{}", refused.err);
    assert!(
        refused.err.contains("without a byte order mark"),
        "{}",
        refused.err
    );
}

/// Windows refuses to rename or delete a file that another program has open,
/// unless that program allowed it. Most do not. These tests hold files the way
/// such a program does.
#[cfg(windows)]
mod held_open {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// Others may read and write the file. Nobody may delete or replace it.
    fn hold(path: &Path) -> fs::File {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(path)
            .expect("an open file")
    }

    fn changed_dataset(tmp: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let inputs = tmp.join("in");
        let (a, _) = two_publications(&inputs);
        let out = tmp.join("data");
        assert_eq!(export(&inputs, &out, &[]).code, 0);
        (inputs, a, out)
    }

    #[test]
    fn a_reader_that_holds_a_retired_file_does_not_fail_the_export() {
        let tmp = tempfile::tempdir().unwrap();
        let (inputs, a, out) = changed_dataset(tmp.path());
        let old = file_of(&out, "transactions", "a");
        let reader = hold(&old);

        // The file is due for removal at once and cannot be removed. The export
        // succeeds, the file stays for its reader, and the journal remembers it.
        change(&a, "XM-DEMO-A", "99");
        let update = export(&inputs, &out, &[]);
        assert_eq!(update.code, 0, "{}", update.err);
        assert!(old.exists());
        let kept = journal(&out).expect("a journal");
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(old.ends_with(kept[0].0.replace('/', "\\")), "{kept:?}");
        assert_eq!(summed(&out), recorded(&manifest(&out)));
        assert_eq!(iati(&["verify", text(&out)]).code, 0);

        // The reader finishes. The next export removes the file.
        drop(reader);
        assert_eq!(export(&inputs, &out, &[]).code, 0);
        assert!(!old.exists());
        assert_eq!(journal(&out), None);
        let clean = tmp.path().join("clean");
        assert_eq!(export(&inputs, &clean, &[]).code, 0);
        assert_eq!(tree(&out), tree(&clean));
    }

    #[test]
    fn a_manifest_held_for_a_moment_is_replaced_once_it_is_released() {
        let tmp = tempfile::tempdir().unwrap();
        let (inputs, a, out) = changed_dataset(tmp.path());
        let before = fs::read(out.join("manifest.json")).unwrap();
        let reader = hold(&out.join("manifest.json"));
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(700));
            drop(reader);
        });
        change(&a, "XM-DEMO-A", "99");
        let update = export(&inputs, &out, &[]);
        release.join().unwrap();
        assert_eq!(update.code, 0, "{}", update.err);
        assert_ne!(fs::read(out.join("manifest.json")).unwrap(), before);
        assert_eq!(summed(&out), recorded(&manifest(&out)));
        assert_eq!(iati(&["verify", text(&out)]).code, 0);
    }

    #[test]
    fn a_manifest_that_stays_held_fails_the_export_and_keeps_the_previous_one() {
        let tmp = tempfile::tempdir().unwrap();
        let (inputs, a, out) = changed_dataset(tmp.path());
        let committed = active(&out);
        let totals = summed(&out);
        let reader = hold(&out.join("manifest.json"));
        change(&a, "XM-DEMO-A", "99");
        let refused = export(&inputs, &out, &[]);
        assert_eq!(refused.code, 4, "{}", refused.err);
        assert!(refused.err.contains("previous export"), "{}", refused.err);
        // Every reader still has the previous export, whole.
        assert_eq!(active(&out), committed);
        assert_eq!(summed(&out), totals);
        assert_eq!(iati(&["verify", text(&out)]).code, 0);

        // Released, the same run goes through and leaves nothing behind.
        drop(reader);
        let update = export(&inputs, &out, &[]);
        assert_eq!(update.code, 0, "{}", update.err);
        let clean = tmp.path().join("clean");
        assert_eq!(export(&inputs, &clean, &[]).code, 0);
        assert_eq!(tree(&out), tree(&clean));
    }
}
