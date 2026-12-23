#!/usr/bin/env python
"""Run the unmodified IATI Tables pipeline against local XML, one timed stage at a time.

The working directory must have been prepared with prepare_registry.py, i.e. contain

    __iatikitcache__/standard/...                (IATI schemas + codelists; fetch_standard.py)
    __iatikitcache__/registry/metadata.json
    __iatikitcache__/registry/data/<prefix>/<dataset>.xml

Nothing in the clone is patched. The script imports `iati_tables` from --src and calls the same functions
that `iati_tables.run_all()` calls, in the same order, with a timer around each:

    stage       upstream function                                   what it does
    ---------   -------------------------------------------------   ------------------------------------------
    standard    extract.download_standard(refresh=False)            no-op when the standard cache exists
    load        load.load_datasets(processes, sample)               lxml parse, per-activity XSD decode
                                                                    (xmlschema, lax), INSERT JSONB -> _raw_activity /
                                                                    _raw_organisation      [process pool]
    flatten     modelling.raw_objects()                             Python flatten of every JSONB object ->
                                                                    _raw_objects           [single process]
    schema      modelling.schema_analysis()                         SQL: infer tables/columns/types -> _fields, _tables
    tables      modelling.postgres_tables()                         SQL: CREATE TABLE AS per object type (+ metadata)
    augment     modelling.augment_transaction()                     downloads IMF rates CSV, adds value_usd,
                                                                    sector_code, sector_codename to transaction
    breakdown   modelling.transaction_breakdown()                   SQL: transaction_breakdown table
    stats       export.export_stats()                               stats.json, activities.json.gz
    sqlite      export.export_sqlite()                              iati.sqlite(.gz/.zip), iati.db.gz  (needs sqlite3, gzip, zip)
    csv         export.export_csv()                                 iati_csv.zip
    pgdump      export.export_pgdump()                              iati.custom.pg_dump, iati.dump.gz  (needs pg_dump)

`--mode run_all` instead calls `iati_tables.run_all(refresh=False, processes=N, sample=S)` once (the documented
entry point), which additionally attempts export_bigquery() (fails harmlessly without credentials) and
upload_all() (skipped without IATI_TABLES_S3_DESTINATION).

Safety: the registry bulk download is disabled in-process (iatikit.download.data raises), S3 / BigQuery
variables are removed from the environment, and no dotenv file is loaded (APP_ENV points at a name that does
not exist).

Example:
    "$IT_PY" -I -B benchmarks/comparators/iati-tables/run_local.py --src "$IT_SRC" --workdir runs/smoke \
        --database-url postgresql://iatitables@127.0.0.1:54391/iatitables \
        --pg-bin "$IT_PG_BIN" --rates-csv cache/imf_exchangerates.csv --processes 5
"""
import argparse
import json
import os
import platform
import resource
import sys
import time

STAGES = ["standard", "load", "flatten", "schema", "tables", "augment", "breakdown", "stats", "sqlite", "csv", "pgdump"]
RATES_URL = "https://raw.githubusercontent.com/codeforIATI/imf-exchangerates/gh-pages/imf_exchangerates.csv"

# ru_maxrss is bytes on macOS and kilobytes on Linux.
_RSS_UNIT = 1 if sys.platform == "darwin" else 1024


def _usage():
    own = resource.getrusage(resource.RUSAGE_SELF)
    kids = resource.getrusage(resource.RUSAGE_CHILDREN)
    return {
        "self_user": own.ru_utime,
        "self_sys": own.ru_stime,
        "children_user": kids.ru_utime,
        "children_sys": kids.ru_stime,
        "self_maxrss_bytes": own.ru_maxrss * _RSS_UNIT,
        "children_maxrss_bytes": kids.ru_maxrss * _RSS_UNIT,
    }


def timed(name, func, results):
    before = _usage()
    started = time.perf_counter()
    error = None
    try:
        func()
    except Exception as exc:  # report and stop: later stages depend on earlier ones
        error = f"{type(exc).__name__}: {exc}"
    wall = time.perf_counter() - started
    after = _usage()
    entry = {
        "stage": name,
        "wall_s": round(wall, 4),
        "parent_cpu_s": round((after["self_user"] - before["self_user"]) + (after["self_sys"] - before["self_sys"]), 4),
        # CPU of reaped child processes: pool workers (load) and sqlite3/gzip/zip/pg_dump (exports).
        "children_cpu_s": round(
            (after["children_user"] - before["children_user"]) + (after["children_sys"] - before["children_sys"]), 4
        ),
        # Peaks are cumulative high-water marks for this Python process / its largest reaped child so far.
        "parent_maxrss_mb": round(after["self_maxrss_bytes"] / 1e6, 1),
        "largest_child_maxrss_mb": round(after["children_maxrss_bytes"] / 1e6, 1),
        "ok": error is None,
    }
    if error:
        entry["error"] = error
    results.append(entry)
    print(f"[stage] {json.dumps(entry)}", file=sys.stderr, flush=True)
    return error is None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--src", required=True, help="path to the iati-tables clone")
    parser.add_argument("--workdir", required=True, help="directory prepared by prepare_registry.py")
    parser.add_argument("--database-url", default=os.environ.get("IT_DATABASE_URL") or os.environ.get("DATABASE_URL"))
    parser.add_argument("--db-schema", default=None, help="value for IATI_TABLES_SCHEMA (dropped and recreated by the tool!)")
    parser.add_argument("--output-dir", default=None, help="IATI_TABLES_OUTPUT (default <workdir>/out)")
    parser.add_argument("--pg-bin", default=os.environ.get("IT_PG_BIN"), help="directory containing pg_dump, prepended to PATH")
    parser.add_argument("--processes", type=int, default=5, help="worker processes for the load stage (upstream default 5)")
    parser.add_argument("--sample", type=int, default=None, help="only process the first N datasets (upstream option)")
    parser.add_argument("--mode", choices=["stages", "run_all"], default="stages")
    parser.add_argument("--stages", default=",".join(STAGES), help=f"comma-separated subset of: {','.join(STAGES)}")
    parser.add_argument(
        "--rates-csv",
        default=None,
        help="serve this local snapshot instead of downloading the IMF exchange-rate CSV during 'augment' "
        "(upstream always downloads it; use this for offline / reproducible runs)",
    )
    parser.add_argument("--timings-json", default=None, help="write the timing report here (default <workdir>/timings.json)")
    args = parser.parse_args()

    if not args.database_url:
        parser.error("--database-url (or IT_DATABASE_URL / DATABASE_URL) is required")

    src = os.path.abspath(args.src)
    workdir = os.path.abspath(args.workdir)
    output_dir = os.path.abspath(args.output_dir or os.path.join(workdir, "out"))
    rates_csv = os.path.abspath(args.rates_csv) if args.rates_csv else None
    timings_path = os.path.abspath(args.timings_json or os.path.join(workdir, "timings.json"))
    registry = os.path.join(workdir, "__iatikitcache__", "registry")

    for required in (
        os.path.join(registry, "metadata.json"),
        os.path.join(registry, "data"),
        os.path.join(workdir, "__iatikitcache__", "standard", "schemas", "203", "iati-activities-schema.xsd"),
    ):
        if not os.path.exists(required):
            parser.error(f"{required} is missing: run fetch_standard.py and prepare_registry.py first")
    os.makedirs(output_dir, exist_ok=True)

    # Module-level code in iati_tables / iatikit reads the environment and the current directory at import
    # time, so everything is set up before the import. Spawned pool workers inherit all of it.
    os.environ["APP_ENV"] = "benchmark-no-dotenv"
    os.environ["DATABASE_URL"] = args.database_url
    os.environ["IATI_TABLES_OUTPUT"] = output_dir
    for name in ("IATI_TABLES_S3_DESTINATION", "GOOGLE_SERVICE_ACCOUNT", "IATIKIT_CONFIG_DATASOURCES_ZIP_URL"):
        os.environ.pop(name, None)
    if args.db_schema:
        os.environ["IATI_TABLES_SCHEMA"] = args.db_schema
    else:
        os.environ.pop("IATI_TABLES_SCHEMA", None)
    if args.pg_bin:
        os.environ["PATH"] = os.path.abspath(args.pg_bin) + os.pathsep + os.environ.get("PATH", "")
    os.chdir(workdir)
    sys.path.insert(0, src)

    import_started = time.perf_counter()
    import iatikit
    import iati_tables
    from iati_tables import export, extract, load, modelling

    import_wall = time.perf_counter() - import_started

    def _no_bulk_download(*_args, **_kwargs):
        raise RuntimeError("registry bulk download is disabled by the benchmark harness")

    iatikit.download.data = _no_bulk_download

    if rates_csv:
        real_get = modelling.requests.get

        class _LocalResponse:
            def __init__(self, path):
                with open(path, encoding="utf-8") as handle:
                    self.text = handle.read()

        def _get(url, *a, **kw):
            if url == RATES_URL:
                return _LocalResponse(rates_csv)
            return real_get(url, *a, **kw)

        modelling.requests.get = _get

    results = []
    total_started = time.perf_counter()

    if args.mode == "run_all":
        timed(
            "run_all",
            lambda: iati_tables.run_all(refresh=False, processes=args.processes, sample=args.sample),
            results,
        )
    else:
        functions = {
            "standard": lambda: extract.download_standard(refresh=False),
            "load": lambda: load.load_datasets(processes=args.processes, sample=args.sample),
            "flatten": modelling.raw_objects,
            "schema": modelling.schema_analysis,
            "tables": modelling.postgres_tables,
            "augment": modelling.augment_transaction,
            "breakdown": modelling.transaction_breakdown,
            "stats": export.export_stats,
            "sqlite": export.export_sqlite,
            "csv": export.export_csv,
            "pgdump": export.export_pgdump,
        }
        wanted = [s.strip() for s in args.stages.split(",") if s.strip()]
        unknown = [s for s in wanted if s not in functions]
        if unknown:
            parser.error(f"unknown stage(s): {unknown}")
        for name in STAGES:
            if name in wanted and not timed(name, functions[name], results):
                break

    total_wall = time.perf_counter() - total_started

    def _version(module_name):
        try:
            from importlib.metadata import version

            return version(module_name)
        except Exception:
            return None

    report = {
        "mode": args.mode,
        "processes": args.processes,
        "sample": args.sample,
        "rates_source": rates_csv or RATES_URL,
        "import_wall_s": round(import_wall, 4),
        "total_wall_s": round(total_wall, 4),
        "stages": results,
        "ok": all(entry["ok"] for entry in results),
        "python": platform.python_version(),
        "platform": platform.platform(),
        "start_method": __import__("multiprocessing").get_start_method(),
        "versions": {
            name: _version(name) for name in ("iatikit", "xmlschema", "lxml", "SQLAlchemy", "psycopg2-binary", "elementpath")
        },
        "workdir": workdir,
        "output_dir": output_dir,
    }
    with open(timings_path, "w") as handle:
        json.dump(report, handle, indent=1)
    print(json.dumps(report, indent=1))
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
