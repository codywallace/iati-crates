# Benchmarks

This suite compares IATI Crates with three open-source IATI tools on the same input and checks every answer before it compares a time. [The report](../docs/benchmarks.md) has the measured results and their limits.

| Script | Purpose |
| --- | --- |
| [synthetic.py](synthetic.py) | Writes a deterministic IATI 2.03 corpus, its monthly rates and independently calculated answers |
| [check_totals.py](check_totals.py) | Compares one tool's totals with those answers and fails on any difference |
| [measure.py](measure.py) | Runs commands in rotating order and records elapsed time, processor time and memory |
| [compare.sh](compare.sh) | Drives the whole comparison and writes `results.json`, `validation.txt` and `sizes.txt` |
| [agree.sh](agree.sh) | Runs every tool once on real publications and reports how far their totals agree |
| [report.py](report.py) | Prints the Markdown table for a `results.json` |
| [load_postgres.py](load_postgres.py) | Loads an exported dataset into PostgreSQL and totals it there |
| [ttfsq.py](ttfsq.py) | Times the journey from nothing installed to a first correct answer |
| [onboard.sh](../scripts/onboard.sh) | Times each install route of a release from an empty directory: archive, wheel through pip, wheel through uv and the crates.io package |
| [versions.sh](versions.sh) | Compiles one program against a published version and against this checkout, and fails if the two disagree on a publication both read |
| [regression.py](regression.py) | Fails when the command needs clearly more processor time or memory than [baseline.json](baseline.json) |
| [datafusion](datafusion) | Experimental embedded query engine, built apart from the workspace |
| [comparators](comparators) | Pinned setup and unmodified run wrappers for each comparator |

## Run the comparison

You need `git`, `curl`, [uv](https://docs.astral.sh/uv/) and Rust. Everything else is downloaded into one directory you choose. Nothing is installed system-wide. Pick a short path outside the repository, because PostgreSQL limits the length of its socket path.

```sh
export IATI_BENCH_HOME=~/iati-bench
uv venv --python 3.12 "$IATI_BENCH_HOME/analyst"
uv pip install --python "$IATI_BENCH_HOME/analyst/bin/python" \
  'duckdb==2.0.1' 'polars==2.2.0' 'pyarrow==27.0.0' 'psycopg[binary]==3.3.10'
export IATI_BENCH_PYTHON="$IATI_BENCH_HOME/analyst/bin/python"

bash benchmarks/comparators/iati-tables/setup.sh
bash benchmarks/comparators/cdfd/setup.sh
bash benchmarks/comparators/iati-cloud/setup.sh     # read the licence note below first
cargo build --locked --profile dist -p iati-cli

bash benchmarks/compare.sh S 5                      # 100,000 transactions, five rounds
bash benchmarks/compare.sh M 3 200 250 20           # 1,000,000 transactions, three rounds
"$IATI_BENCH_PYTHON" benchmarks/report.py "$IATI_BENCH_HOME/runs/S/results.json" --transactions 100000
```

`IATI_BENCH_WORKERS` sets how many workers IATI.cloud indexes with. `IATI_BENCH_LOAD_JOBS` sets how many publications the PostgreSQL loader copies at once, 4 by default. `IATI_BENCH_STAGE=validate` repeats only the checks for a run that has already been timed. Add `--save benchmarks/results/NAME` to `report.py` to keep a run's raw results with local paths replaced. [results](results) holds the runs behind the report.

The comparison starts a private PostgreSQL, Solr and MongoDB on loopback ports and leaves them running for the next run. Stop them when you finish.

```sh
bash benchmarks/comparators/iati-tables/pg.sh stop
bash benchmarks/comparators/iati-cloud/solr_ctl.sh stop
bash benchmarks/comparators/iati-cloud/mongo_ctl.sh stop
```

The three setup scripts were assembled from the commands that built the measured environments. The run wrappers were exercised exactly as they are here. A setup step that fails on a fresh machine is a defect in this suite, so please report it.

## How a run stays fair

1. **One input.** `synthetic.py` writes the corpus once. Every tool reads the same bytes, and `SHA256SUMS` records them.
2. **Answers first.** The generator totals what it wrote with Python decimals while it writes. `expected.json` holds those totals by type, year and currency, the same divided among recipients, and both converted to US dollars. No tool's output is used as the expectation.
3. **Validation before timing claims.** `compare.sh` checks every tool against `expected.json` and writes the outcome to `validation.txt`. A ratio is published only for a tool whose answer passed.
4. **Rotation.** After one unmeasured warm-up round, each round runs every command once, starting from a different command each time. Each command starts from an empty destination.
5. **Whole cost.** Processor time comes from the operating system for each command. Servers are sampled separately, because a client that waits on PostgreSQL or Solr has not finished the work itself.
6. **Unmodified comparators.** Each comparator runs its own code at a pinned commit with its own locked dependencies. The wrappers only point it at local files and local servers.
7. **Disclosed conditions.** `results.json` records the platform, processor count, load average before and after, tool versions and every run, not only the medians.

Memory has two columns. **Peak process** is the largest single process, from the operating system. **Process tree** is the sampled total of a command's processes and can count shared pages twice. A command shorter than the 0.2 second sampling interval has no tree figure.

## Check agreement on real publications

Real publications have no independently calculated answer. `agree.sh` therefore shows agreement and not correctness. It runs each tool once on a directory of XML, compares every tool's totals by type, year and currency with IATI Crates' and counts the differences.

```sh
bash benchmarks/agree.sh /path/to/xml real
```

The tools accept different publications, so two comparisons are made like for like:

- **IATI Tables** is also compared on the publications IATI Crates accepted. `IT_SKIP` gives [totals.sh](comparators/iati-tables/totals.sh) the names to leave out.
- **The CDFD flattener** is also compared one activity at a time by [activities.py](comparators/cdfd/activities.py), which then counts the activities it left out and says what they declare.

Each comparison prints an `agreement:` line that sorts the groups into identical, within the tolerance, different in amount, different in count and present on one side only. IATI.cloud's own outcome for each dataset is counted, because on real files it reports some as not indexed.

Draw no speed ratio from it. The tools have not done the same work. A tool that fails is recorded with the end of its output and the others still run. Keep the publications and the results outside the repository.

## What the corpus contains

Each publication reports as `XM-DEMO`. Activities have one to three recipient countries whose percentages total 100, sometimes a region, and one to three sectors. Transactions are disbursements, commitments, expenditure, incoming funds and incoming commitments. A third carry their own currency, about three in a hundred are negative, and each value date falls up to 45 days before its transaction date, so converting at the wrong date gives a wrong answer. Rates are invented monthly figures for nine currencies.

`--revise N` changes one publication and nothing else. It is how the suite tests an incremental refresh.

The corpus is valid and tidy. Real publications are not, and that changes the comparison. See [the limits](../docs/benchmarks.md#limits).

## The comparators

| Tool | Pinned at | Licence | What the wrapper runs |
| --- | --- | --- | --- |
| [IATI Tables](https://github.com/IATI/iati-tables) | `c5dfa560` | MIT | Its own load, flatten and PostgreSQL stages on a local registry copy |
| [CDFD data backend](https://github.com/iati-data-access/data-backend) with [iati-flattener](https://github.com/iati-data-access/iati-flattener) | `05a90f95`, `7843b433` | AGPL-3.0 | The flattener the backend's lock installs, on local files, with reference data served from a local mirror |
| [IATI.cloud](https://github.com/zimmerman-team/IATI.cloud) | `f51e41d2`, release 6.6.1 | MIT | Its dataset indexing function against a local Solr 9.8.1 and MongoDB |

Full commit identifiers, download checksums and version pins are in each `env.sh`, `setup.sh` and `fetch_deps.sh`.

- **Licences.** The suite downloads these tools at run time and stores none of their code. MongoDB Community Server, which IATI.cloud needs, is under the Server Side Public License. Read its terms before you run that setup.
- **Departures from upstream.** IATI Tables: `fastavro` 1.9.5 on macOS arm64, because the locked version has no wheel there. CDFD: `psycopg2-binary` in place of `psycopg2`, plus `setuptools`. IATI.cloud: none in its Python environment. It runs from a virtual environment instead of its Docker images.
- **Stable dataset identity.** IATI.cloud's helper for local files names a dataset by the MD5 of its content, so a changed file would be indexed beside its old copy. The wrapper's `--stable-ids` names it by organisation and file name, as a registry identifier would, so a refresh replaces the old documents.
- **Equal rates.** The CDFD flattener prices with its own daily table. `rates_to_cdfd.py` writes the corpus's monthly rates into that table's format so both tools price with the same numbers.

## Time the first answer

```sh
"$IATI_BENCH_PYTHON" benchmarks/ttfsq.py "$IATI_BENCH_HOME/ttfsq" --out ttfsq.json
```

The destination must not exist. The script installs Rust, installs the released command from crates.io, creates a Cargo project from the released crate and creates a Python environment, each with empty caches inside that directory. It lists what the machine already had. The first answer is checked against the sample's known values, so a wrong answer fails the journey instead of scoring a fast time. [onboard.sh](../scripts/onboard.sh) times the released archive and wheels in the same way, from their public addresses.

## Guard against a regression

```sh
cargo build --locked --profile dist -p iati-cli
python3 -B benchmarks/regression.py
```

The script writes the 100,000 transaction corpus, checks the command's totals against the generator's answers and runs five workloads on one thread. It compares the least-disturbed processor time and the median peak memory with [baseline.json](baseline.json), and exits with status 1 when one needs more than 1.5 times the recorded processor time or 1.3 times the recorded memory. Processor time is compared only on the processor that recorded the baseline. `--update` records a new baseline after an intended change. It uses only Python's standard library.

## The embedded engine experiment

[datafusion](datafusion) is a separate Cargo package with its own lock file. It is not a workspace member, so the workspace never downloads or builds the engine.

```sh
cd benchmarks/datafusion
cargo build --release
./target/release/iati-query-prototype DATASET sql "SELECT count(*) FROM transactions" --explain
./target/release/iati-query-prototype DATASET totals --type 3 --by recipient
./target/release/iati-query-prototype DATASET totals --type 3 --sector 11110 --sql duckdb
```

`DATASET` is a directory written by `iati export`. `--memory MEGABYTES` and `--partitions N` set the engine's memory limit and parallelism. [The architecture record](../docs/architecture.md) has what was measured with it.
