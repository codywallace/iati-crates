# Adoption and developer experience review

Reviewed on 22 December 2026 against the source that followed the 0.2.0 release, and updated on 23 December 2026 for the 0.3.0 source. The review asks one question for five kinds of user: **how long does it take to reach a first answer that is financially correct, and what gets in the way?**

Every number here comes from a script. No person other than the author has been observed using the tools, so nothing on this page is evidence of human usability. The [last section](#what-only-people-can-tell-us) says what that evidence would need.

## Who can get an answer today

The first question is always the same: total disbursements by year and currency for the [bundled synthetic sample](../crates/iati-cli/README.md). The answer is checked against the sample's known values.

| User | Route | Typed commands | Clean start | Repeat |
| --- | --- | ---: | ---: | ---: |
| Rust developer | New Cargo project, released `iati-crates`, README program | 2, plus 3 file edits | 4.3 to 4.9 s | 0.1 s |
| SQL analyst | `cargo install --locked iati-cli`, `iati sample`, `iati totals` | 3 | 28 to 29 s | 0.005 s |
| Python or Polars user | New environment with DuckDB and Polars over the exported Parquet | 4 | 10.3 to 15.5 s | 0.06 to 0.07 s |
| Data engineer | `iati export` on a schedule, `iati verify`, read `manifest.json` | 2 | under 0.02 s for the sample | 0.005 to 0.008 s |
| Researcher with little software experience | Download the released executable, check it, unpack it, then `iati sample` and `iati totals` | 6 | 1.1 to 1.4 s | 0.005 s |

- **These rows were timed on 23 December 2026 with the published 0.3.0 packages and executables**, on one laptop that was in use.
- **Clean start** means empty package caches, a new build directory and a new Python. Each range is the two complete runs made on this machine. Installing Rust adds 13.0 to 18.6 s to the first two rows.
- **The researcher's row includes the download and its checksum.** [onboard.sh](../scripts/onboard.sh) ran it three times from the release's public address. On five kinds of hosted runner the same route took 0.3 to 2.0 s, and `cargo install` took 59 to 415 s. The [benchmark report](benchmarks.md#from-the-public-030-release) has every platform and route.

The [benchmark report](benchmarks.md#time-to-first-successful-query) has every step, the machine, what was already installed and the command that reproduces the table.

### Against the five-minute target

| Journey to a first correct answer | Measured | Five-minute target | One-minute target |
| --- | ---: | :---: | :---: |
| Download the executable, check it, unpack it | 0.3 to 2.0 s on six machines | Met | Met |
| The wheel with pip or uvx | 0.3 to 7.7 s on six machines | Met | Met |
| `cargo install`, with Rust present, on this laptop | 33 and 43 s | Met | Met |
| The same on hosted runners | 59 to 415 s | Missed on the Intel macOS runner, met on the other four | Missed, except one run of 59 s |
| Install Rust, then `cargo install`, on this laptop | 40.8 and 47.2 s | Met | Met on this machine |
| Install Rust, new project with the released crate, on this laptop | 17.9 and 22.9 s | Met | Met |

The compile is the whole cost of the Rust route: 23 to 24 s inside the 28 to 29 s on twelve cores, and one to seven minutes on hosted runners. A slower laptop will not reach one minute by compiling. The released executable reached it on every machine tried, and it removes the toolchain for people who should never need one.

### How much the user has to write

| Tool | To get totals by year and currency |
| --- | --- |
| `iati` command | One command |
| IATI Crates Parquet and DuckDB | 5 lines of SQL, no join |
| IATI Crates Parquet and Polars | 9 lines |
| IATI Crates in Rust | 24-line program from the README |
| IATI Tables | 5 lines of SQL with a join, because the analyst must apply the default currency |
| CDFD flattener output | About 15 lines of Python to re-add country and sector rows. Transactions cannot be counted. |
| IATI.cloud | A nested Solr facet request and client code to merge default currencies |

### Cost of the first build

| Build | Elapsed | Notes |
| --- | ---: | --- |
| Released `iati-crates` 0.3.0, default features, debug | 2.1 s | 2.0 to 2.6 s more to download dependencies |
| The same after editing `main.rs` | 0.22 to 0.23 s | |
| `iati` 0.3.0 from crates.io, release | 23.0 to 23.9 s | 15.8 MB executable. Downloading the package and its dependencies adds about 4 s |
| `iati` from a checkout before 0.3.0, release | 22.3 to 29.2 s | 121 packages, 93 MB of sources, 13.0 MB executable |
| The same with four jobs | 54.6 s | 187 s of processor time, 678 MB peak compiler memory |
| `iati` 0.3.0 as released, `dist` profile | built in CI | 11.1 to 15.5 MB by platform, a 3.6 to 4.3 MB download. The macOS and Windows programs link only system libraries, and the Linux ones are static |

Default library builds stay light because Arrow, Parquet and `clap` are behind features or in the separate command package.

## What was fixed in this change

Each item was reproduced first and has a test or a recorded run. Items 18 to 28 come from an independent review of the finished command by a second reviewer that had not written it. Each was confirmed against the code and replayed on the build from before the fix.

| # | Severity | Problem and who it hurt | Fix | Verified by |
| ---: | --- | --- | --- | --- |
| 1 | High | The root README still showed an unreleased wrapper and a path dependency while all eleven crates were on crates.io. A newcomer could not tell how to install. | Registry install first, generated from the recorded release. Path dependency moved into a collapsed block. | `scripts/workspace.py check`, `scripts/test_workspace.py`, a clean registry build |
| 2 | High | Nobody could answer the first question without writing Rust. | The `iati` command with a built-in sample, totals, export and verify. | 25 integration tests in `crates/iati-cli/tests/cli.rs`, the timed journeys |
| 3 | High | The transaction batch stopped on a missing currency and valued only disbursements. Full-model money dates were text. SQL users had to cast and could not see what was missing. | `iati_arrow::view` tables with real dates, nullable currency, every transaction type and a documented key. | `crates/iati-arrow/tests/view.rs`, three engines agreeing on 11.6 million real transactions |
| 4 | High | Joining payments to sectors or countries multiplies money, and each user had to invent an allocation rule. | One stated policy in `iati_transform::shares`, with `recipients` and `sectors` tables whose parts add up to each payment. | `crates/iati-transform/tests/reconciliation.rs`, reconciliation queries in `analytics/dataset.sql` |
| 5 | High | In extended reading, one sector without a code or one percentage above 100 cost the whole publication. 1,089 of 13,057 real publications were refused. | The classification is kept as written and the payment stays whole and `unresolved`. `strict` still refuses. 520 are refused now. | `crates/iati-xml/tests/stream.rs`, `coverage.rs`, the snapshot run |
| 6 | Medium | Errors read `activity Some("X") #1, transaction #0`. | `file: byte N at path, record N (id), transaction N: cause`, with parts left out when they do not apply. | `crates/iati-xml/tests/stream.rs` |
| 7 | Medium | Amounts such as `1234.5600000000001` failed the Arrow export. | Rounded half to even at twelve places, with the published text kept in `exact_amount` and the count in the manifest. 987 real amounts are affected. | `crates/iati-cli/tests/cli.rs` |
| 8 | Medium | The relational example parsed a whole file and opened three outputs per record. A 53 MB publication of 3,032 records became 9,096 files in 1.7 s with 447 MB of memory. | `relational::Writer` writes many records to three files in bounded row groups: 0.8 s and 191 MB for the same rows and the same money total. A failed run removes its new directory. | `crates/iati-arrow/tests/relational_writer.rs`, both examples run on that publication |
| 9 | Medium | The download badge and registry list were edited by hand and were stale. | One dated total generated from `.github/registry.toml`. A failed refresh keeps the old total. Rendering stays offline. | `scripts/test_workspace.py` |
| 10 | Medium | `iati totals --to USD` exited 0 when some payments had no rate. A pipeline could miss the gap. | `--require-complete` exits 5 when a selected payment has no currency or no rate. | `crates/iati-cli/tests/cli.rs` |
| 11 | Low | `bash scripts/dev.sh quick` failed with a `tomllib` traceback on the macOS system Python 3.9. | The script names the required Python version first. | Run with `/usr/bin/python3` |
| 12 | Low | A collection with no activities was refused. | It is an empty publication. | `crates/iati-cli/tests/cli.rs` |
| 13 | High | `iati totals --format csv` wrote a field with a comma, a quote or a line break as it stood. A real publication uses the recipient code `1027 - Eastern Africa, Regional`, which shifted every later column. Undeclared and unresolved amounts also shared one key. | Fields are quoted when needed, and `--by` adds a `basis` column. | `crates/iati-cli/tests/cli.rs`. The snapshot's 30,932 recipient groups now match the embedded engine exactly. |
| 14 | Medium | Text from a publication reached the terminal unchanged in tables and error messages. A control character such as U+009B could recolour or rewrite the screen. | The table and the diagnostics show such characters as escapes. CSV and JSON keep the published text. | `crates/iati-cli/tests/cli.rs` |
| 15 | Medium | `iati totals` built all six tables for every question, divided shares with big integers and kept one result for each publication until the end. | It builds only the tables the question reads, divides in 128-bit integers when the product fits and folds each publication in as it finishes. One million transactions: 2.16 to 1.44 s on one thread, 129 to 42 MB on twelve. Export is 11% faster. | `Builder::only` and the two division paths are tested against each other. Interleaved runs gave identical answers and byte-identical Parquet files. |
| 16 | Low | A publication whose totals overflowed 38 digits part-way through merging left its earlier groups in the answer. | A publication is added whole or not at all. | Unit test in `crates/iati-cli/src/totals.rs` |
| 17 | Medium | The PostgreSQL loader deleted by dataset in every table for every publication, on one connection. | It records what it stored, skips an unchanged publication, replaces a changed one through the key index and can load several at once. 1.8 million rows: 3.67 to 1.73 s. | `analytics/dataset.py --postgres` now also replaces every publication and interrupts a load, and requires unchanged totals each time |
| 18 | High | After `--skip-refused`, a run with other settings kept a refused publication's old rows beside the new ones, and a later run could mark them `current`. | A refusal is looked up before the unchanged shortcut. Under other settings a refused publication has no rows until it is accepted. | `a_refused_publication_is_not_served_under_other_settings` |
| 19 | High | A run with other settings removed every publication it did not name, without `--prune`. | It exits with 4 and changes nothing unless every publication is named or `--prune` is given. | `other_settings_must_name_every_publication_or_prune` |
| 20 | High | `iati totals --by` added a code from two code lists into one group, and counted the parts of a payment as transactions. On the real snapshot 243 of 30,932 recipient groups mixed two lists. | A `vocabulary` column, and each transaction counted once in a group. The CSV header changed. | `a_code_is_totalled_within_its_own_list`, and the full snapshot against the query experiment |
| 21 | High | A manifest from elsewhere could name a file outside the dataset, and the export deleted it as an old copy. | The manifest is checked when it is read. Each path must be the file the command writes for that table and publication. | `a_manifest_cannot_point_outside_its_dataset`, unit test in `dataset.rs` |
| 22 | Medium | A failed read or write was recorded as a refusal of the publication, and the stored refusal answered for every later run. | A failure ends the run with exit code 1 and stores nothing. One file handle serves the checksum and every pass, and a file that changes while it is read ends the run. | `an_input_that_cannot_be_read_is_a_failure_not_a_refusal`, unit tests in `dataset.rs` and `input.rs` |
| 23 | Medium | After an interrupted run the next run republished publications it was not given without checking them, lost the mark of the interruption when it was itself refused, and left files that no manifest listed. Old files were deleted before the new manifest was in place. | Kept publications are checked by checksum first, the mark survives, unlisted files are removed and old files go only after the manifest is replaced. | `after_an_interrupted_run_kept_publications_are_checked` |
| 24 | Medium | A first export that was cut short left a directory that every later run refused. | A directory holding only the staging mark and table directories is taken up again. | `an_interrupted_first_export_can_be_run_again` |
| 25 | Medium | Names that differ only in letter case shared files on volumes that ignore case. | Refused with exit code 4 before any work. | `names_that_differ_only_in_case_cannot_share_a_dataset` |
| 26 | Medium | A small crafted record could ask for more text than one Arrow column can address, which panics, or for millions of rows. | `view::Builder::push` bounds what one batch can hold and refuses the activity before it appends a row. The largest real activity uses 2% of the bound. | `a_record_that_asks_for_too_much_output_is_refused_before_any_row`, and the full snapshot exported with no new refusal |
| 27 | Low | `allocations.percentage` was empty for a published percentage outside 0 to 100, so a reader could not see why a payment stayed whole. | The published value is stored. | `a_percentage_is_stored_as_published_even_out_of_range` |
| 28 | Low | The dataset guide said a reader that follows the manifest never mixes two runs. File names were stable, so a changed publication's files were replaced a moment before the manifest. | The guide stated the window. Item 29 then removed it. | `analytics/dataset.py` |

Items 29 to 37 were proposals P, Q, R, S, T, L and M and parts of C and I in the first review. They are implemented in 0.3.0.

| # | Severity | Problem and who it hurt | Fix | Verified by |
| ---: | --- | --- | --- | --- |
| 29 | High | A reader could see the files of two exports at once, and a pattern over a table directory was the documented way to read. | Format `iati-dataset/v2`. Files are immutable and named by a digest of their content. The manifest is replaced in one step and is the only list of current files. Files it stops listing stay for `--retain`. `iati files`, `iati sql` and `iati rows` name the files, so no reader parses the manifest or uses a pattern. | `readers_see_one_whole_export_while_others_replace_it`, which fails when retention is removed, and six more tests in `crates/iati-cli/tests/dataset.rs`. `crates/iati-cli/tests/engines.rs`. `scripts/engines.py` reads through one export while the next replaces it. |
| 30 | Medium | A stored refusal was trusted by every build that carried the same version number. | The manifest records the build as a commit or a digest of the source. Another build, or other settings, reads every publication again, including each one refused before. `--rebuild` does so on request. | `a_changed_policy_or_build_reads_a_refused_publication_again`. On the real snapshot this build refuses 466 publications where the earlier one refused 520. |
| 31 | Medium | A type code published as `"3 "` looked like `3` in every table and message, `--type 3` passed over it without a word, and nobody could say how many payments were affected. | Such a code is shown in quotes and counted in the answer and the manifest. `--codes trimmed` and `iati_transform::Codes::Trimmed` read it as `3`. The default still keeps what was published. | `white_space_around_a_code_is_shown_counted_and_read_as_asked`, `crates/iati-transform/tests/codes.rs`. The snapshot has 280 such type codes and 202 such classification codes. |
| 32 | Medium | UTF-16 input was refused with a message about UTF-8. 53 real files were affected. | The financial reader decodes UTF-16 with a byte order mark in both byte orders. Every other encoding is refused by name. | `crates/iati-xml/tests/encoding.rs`, `utf_16_publications_give_the_answers_of_their_utf_8_form`. All 53 files are read. |
| 33 | Medium | One invalid record cost its whole publication, with no way to keep the rest. | `Options::recover` and `--skip-invalid-records` leave such a record out where its boundaries are reliable. Each omission is named and counted, the result is marked incomplete and the exit code is 3. The strict default is unchanged. | Twelve tests in `crates/iati-xml/tests/recover.rs`, `an_invalid_record_is_left_out_only_when_asked_and_always_counted` |
| 34 | Medium | The typed question and its grouping rules lived in the command and in an experiment, and no generated SQL had an independent check. | `iati_transform::request` holds the question, groups rows from XML and writes the same question as SQL. `iati sql --totals` uses it. | `scripts/engines.py`: 288 questions answered alike by the XML reader, the DuckDB module, the DuckDB program and PostgreSQL, against figures calculated from the XML by separate code. A deliberately wrong rounding rule fails the check. |
| 35 | Medium | Loading PostgreSQL needed the Python loader and one transaction per publication. | `iati sql --dialect postgres` writes a `psql` script that copies every table inside one transaction and pins each step to one export. 1.8 million rows loaded in about 2.5 s here. The Python loader took 1.8 to 7.5 s in the same session, so no speed-up is claimed. | `a_postgresql_load_is_one_transaction_pinned_to_one_export`, and the load, repeat, conflict and rollback cases in `scripts/engines.py` |
| 36 | Low | The changelog headed the released 0.2.0 as unreleased. | Retitled with its publication date. | `CHANGELOG.md` |
| 37 | Low | Only macOS on Apple silicon was tested. | [CI](../.github/workflows/cli.yml) tests the command on Linux, macOS and Windows, builds five targets and installs each on a machine that did not build it. The Windows run includes replacement while a reader holds a file open. | The `Command` workflow |

### What good errors look like now

```text
$ iati totals truncated.xml
error: 1 of 1 inputs refused. No totals were produced. Pass --skip-refused to total the others
truncated.xml: byte 600 at iati-activities/iati-activity, record 1 (GB-CHC-999999-01): XML: syntax error: tag not closed: `>` not found before end of input

$ iati totals nocurrency.xml
3     2020    (none)               1      10
1 selected transactions declare no currency and are totalled apart

$ iati totals norate.xml --to USD --rates rates.json
0 converted to USD at value-date monthly rates, 1 excluded
  excluded 1: missing-rate

$ iati export nocurrency.xml --out notempty
error: notempty is not empty and holds no manifest.json. Choose an empty or new directory
```

A failed write leaves the previous manifest in place and the next run repairs the destination. A refused input publishes nothing unless `--skip-refused` is given, and the manifest then says `"complete": false`.

## Follow-up list

Every remaining proposal has a place here, in priority order, with what was decided and the test that pins today's behaviour or would accept the change. Letters are those of the first review, and items without one are new. **Breaking** marks a change that needs a breaking release.

| Priority | Item | Disposition | Test |
| ---: | --- | --- | --- |
| 1 | **A, B. Executables and the registry package.** People who do not program had no route to the command. | **Released in 0.3.0.** `iati-cli` is on crates.io with the libraries. Executables for five targets and wheels built from them are attached to its GitHub release, with checksums and build provenance. Each route was then installed from the public address on five kinds of runner. | `scripts/rehearse.py` installs the packaged command and checks its first answer. `scripts/dist.py verify` checks a complete set. `scripts/onboard.sh` installs each route on five platforms without a compiler. |
| 2 | **What only people can tell us.** Every onboarding number is scripted. | **Open.** Needs participants. The [last section](#what-only-people-can-tell-us) describes the study. | Completion without help and wrong answers accepted as right, per task |
| 3 | **C. Version 1 files.** 363 of the 466 publications still refused on the snapshot declare version 1. | **Deferred** until a mapping is verified. The reader keeps a clear message: `unsupported version 1.05. This reader accepts IATI 2.01, 2.02 and 2.03`. Reading them silently as 2.x would misread codes. | The message is pinned in `crates/iati-xml/tests/stream.rs` and `recover.rs`. Acceptance needs a fixture for each mapped element and code list, totals calculated independently, and the 363 files compared with a tool that reads them. |
| 4 | **G. Missing value date.** 27 publications are refused because a transaction has none. | **Deferred and off.** No fallback exists. A fallback to the transaction date changes pricing, so it needs an explicit option, a mark on every affected row and a count in the manifest. Today `--skip-invalid-records` leaves such a record out and counts it. | `faults()` in `crates/iati-xml/tests/recover.rs` pins the refusal. Acceptance needs unchanged default totals, and converted totals under the option recalculated by hand. |
| 5 | **I. PostgreSQL load cost and size.** Loading is still the slowest step, and the generic full-model tables are several times larger than purpose-built ones. | **Continuing.** The one-transaction load is delivered as item 35. Binary `COPY` and narrower tables come next and do not hold a release. | `scripts/engines.py` for correctness. `benchmarks/compare.sh` records time and size. |
| 6 | **Record recovery in the full-model tables.** With `--full`, a publication the full-model reader cannot accept is refused whole even under `--skip-invalid-records`. | **Open.** The analyst tables recover. The full-model reader needs the same record boundaries. | `an_invalid_record_is_left_out_only_when_asked_and_always_counted` covers the analyst tables. Acceptance needs the same counts in `nodes`, `fields` and `money`. |
| 7 | **D, E. Reader options.** `Options::default()` omits sectors and recipients and refuses 2.01 and 2.02, and `extended` turns on three things together. | **Deferred. Breaking.** A named constructor for analytics can come first. Separate fields, and whether `Options` should stop accepting struct literals, are the owner's API decision. | `crates/iati-xml/tests/stream.rs` pins the defaults. |
| 8 | **F. Organisation files in `xml::open`.** The error does not name the reader to use. | **Open.** Small. | A test for the message on `zambia-2.03.xml` |
| 9 | **H. Grouping by country or sector in Rust.** | **Partly delivered.** `request` and `shares` give the rules and the division. `Totals` itself does not group by them yet. | `crates/iati-transform/tests/reconciliation.rs`. Acceptance needs `Totals` to equal `Request::group` on the sample. |
| 10 | **Other encodings in the financial reader.** Two files on the snapshot declare an encoding it does not decode. The full-model reader accepts declared ISO-8859-1. | **Open.** | `other_encodings_are_refused_and_never_guessed` pins the refusal. Acceptance needs activities equal to those of the UTF-8 form. |
| 11 | **Signed executables.** macOS and Windows may warn about a downloaded program from an unidentified developer. | **Blocked on signing identities**, which only the owner can obtain. Checksums and build provenance are published instead. | `gh attestation verify` on each file |
| 12 | **A Python package index.** The wheels are attached to the GitHub release only. The name `iati` on PyPI belongs to another project. The wheels' own name, `iati-cli`, was unregistered there on 23 December 2026, so anyone could take it, and `pip install --upgrade iati-cli` would then fetch their files. | **Owner decision.** No name is claimed. Until one is, the documentation installs and upgrades by address. | `scripts/onboard.sh wheel` and `uvx` from the release files |
| 13 | **More targets and installers.** Windows on ARM, a glibc build if the static Linux build proves slower under load, and package managers. | **Open.** Measure first. | The `Command` workflow and `benchmarks/compare.sh` on Linux |
| 14 | **The whole workspace on macOS and Windows.** CI runs the libraries on Linux and the command on three systems. | **Open.** | A workspace test job on each system |
| 15 | **O. Faster SHA-256 on ARM.** | **Deferred.** A dependency decision across five crates. | Export profile before and after, identical checksums |
| 16 | **J. Manifest size.** 32 MB for a 13,057-publication snapshot. | **Open.** A compact form must keep the manifest the only list of current files. | `iati verify` and `iati files` unchanged on the snapshot |
| 17 | **K. Export memory grows with `--jobs`.** About 610 MB at twelve jobs on the snapshot. | **Open.** | Peak memory in `benchmarks/compare.sh` |
| 18 | **N. Fetching publications.** The command reads local files only. | **Open.** An explicit, opt-in step that records the source revision. See [inputs](architecture.md#inputs). | Offline fixtures for the index, and a recorded revision in the manifest |
| 19 | **An embedded query engine.** | **Decided: not in the default build.** The exporter with external engines stays the primary design. The [architecture page](architecture.md) names the evidence that would change this. | `scripts/check.sh` fails if the command gains an engine or network dependency. |
| 20 | **Data Commons.** | **Offline mapping only.** Nothing is submitted until an import has been shown to work. | `analytics/datacommons.py` |

## Discoverability and naming

Observed while following the documentation as a newcomer would.

- **Feature names.** `analytics`, `arrow`, `parquet` and `full` overlap. The crate table now states what each facade feature enables, but `iati-arrow` uses `full` where the facade says `analytics`.
- **Two readers.** The financial reader and the full-model reader accept different files. The [coverage guide](coverage.md) explains it, yet nothing in an error points there.
- **Two analytical shapes.** The released `nodes`, `fields` and `money` tables answer anything but need joins. The new flat tables answer the common questions directly. The README now leads with the flat tables and keeps the full model one click away.
- **Keys.** `snapshot`, `dataset` and the ordinals are the same in every table and are named in each file's metadata, so a loader can build its constraints without reading the documentation.
- **Dates.** `transaction_date` reports and `value_date` prices. Both column descriptions say so.

## What only people can tell us

The timings above measure machines. They cannot show whether a person finds the right page, understands `currency_source`, or trusts a refused file message. A small study would settle that.

- **Who.** Three to five people from each group. None should have used the project.
- **Tasks.** Install. Answer the first question. Export and query in their own tool. Explain one total back to its transactions. Rerun after one file changes. Recover from a malformed file.
- **Measure.** Completion without help, time on task, wrong answers accepted as right, and the points where they stopped to search.
- **Count as success.** A correct answer the person can explain. A fast wrong answer is a failure.

Until that is done, describe the onboarding numbers as scripted measurements.
