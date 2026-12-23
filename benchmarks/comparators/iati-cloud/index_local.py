#!/usr/bin/env python3
"""Index local IATI XML files through IATI.cloud's own direct-indexing code.

What runs here is the project's per-dataset entry point,
``direct_indexing.processing.dataset.fun(dataset, update, draft)`` - the function the
Celery task ``direct_indexing.metadata.dataset.subtask_process_dataset`` calls for every
dataset - against a local Solr and a local MongoDB.  The registry download, RabbitMQ,
Celery workers, PostgreSQL and the Django web tier are not involved: nothing on this code
path touches them.

Nothing in the clone is modified.  The wrapper
  * points ``DJANGO_SETTINGS_MODULE`` at ``ic_bench_settings`` (project settings with the
    dataset work area redirected out of the clone),
  * stages each XML file as ``<work>/iati-data-main/data/<org>/<name>.xml`` (the layout of
    the Code for IATI data dump the project normally unzips),
  * builds the registry-style metadata dict the project expects, and
  * optionally wraps a handful of module attributes with timers (no file is patched).

Run with the comparator venv in isolated mode, for example:

  "$IC_PY" -I benchmarks/comparators/iati-cloud/index_local.py --clear --input CORPUS_DIR

The JSON report goes to stdout (or --report); the exit status is non-zero when any
dataset or any Solr post failed.
"""
from __future__ import annotations

import argparse
import copy
import functools
import hashlib
import json
import os
import re
import shutil
import sys
import threading
import time
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

HARNESS_DIR = Path(__file__).resolve().parent
# Clone, runtimes and working data live outside the repository. Source env.sh first.
IC_ROOT = Path(os.environ["IC_ROOT"])
INDEX_SUCCESS = "Successfully indexed"
EMPTY_POSTS = {"posts": 0, "failed_posts": 0, "json_bytes": 0, "thread_seconds": 0.0, "failures": []}

_STATE: dict = {}


# --------------------------------------------------------------------------- timers
class StageTimers:
    """Thread-safe accumulators.  ``seconds`` are summed over calls, so stages that run in
    the project's thread pool (Solr posts of subtype chunks, their json dumps) are
    thread-seconds, not wall time."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self.seconds: dict[str, float] = defaultdict(float)
        self.calls: dict[str, int] = defaultdict(int)
        self.posts: dict[str, dict] = {}

    def add(self, stage: str, seconds: float) -> None:
        with self._lock:
            self.seconds[stage] += seconds
            self.calls[stage] += 1

    def post(self, core: str, size: int | None, seconds: float, result: str) -> None:
        with self._lock:
            entry = self.posts.setdefault(core, dict(EMPTY_POSTS, failures=[]))
            entry["posts"] += 1
            entry["json_bytes"] += size or 0
            entry["thread_seconds"] += seconds
            if result != INDEX_SUCCESS:
                # The project ignores the result of subtype chunk posts, so count every one.
                entry["failed_posts"] += 1
                entry["failures"].append(str(result)[:500])

    def wrap(self, stage: str, fn, pooled_stage: str | None = None):
        """Time ``fn`` under ``stage``; calls made from the project's chunk thread pool are
        booked under ``pooled_stage`` instead (those are thread-seconds, they overlap)."""

        @functools.wraps(fn)
        def timed(*args, **kwargs):
            start = time.perf_counter()
            try:
                return fn(*args, **kwargs)
            finally:
                on_main = threading.current_thread() is threading.main_thread()
                self.add(stage if on_main or not pooled_stage else pooled_stage, time.perf_counter() - start)

        return timed

    def snapshot(self) -> dict:
        with self._lock:
            return {
                "seconds": dict(self.seconds),
                "calls": dict(self.calls),
                "posts": copy.deepcopy(self.posts),
            }


class TimedNamespace:
    """Stands in for a module-level name (``ET``, ``bf``, ``json``) inside one project
    module; times the listed callables and forwards every other attribute."""

    def __init__(self, target, timers: StageTimers, stages: dict[str, str | tuple[str, str]]) -> None:
        self._target = target
        for attr, stage in stages.items():
            main_stage, pooled_stage = stage if isinstance(stage, tuple) else (stage, None)
            setattr(self, attr, timers.wrap(main_stage, getattr(target, attr), pooled_stage))

    def __getattr__(self, name):
        return getattr(self._target, name)


def _diff(after: dict, before: dict) -> dict:
    seconds = {
        key: round(value - before["seconds"].get(key, 0.0), 6)
        for key, value in after["seconds"].items()
        if value - before["seconds"].get(key, 0.0) > 0
    }
    calls = {
        key: value - before["calls"].get(key, 0)
        for key, value in after["calls"].items()
        if value - before["calls"].get(key, 0) > 0
    }
    posts = {}
    for core, entry in after["posts"].items():
        prev = before["posts"].get(core, EMPTY_POSTS)
        if entry["posts"] - prev["posts"] > 0:
            posts[core] = {
                "posts": entry["posts"] - prev["posts"],
                "failed_posts": entry["failed_posts"] - prev["failed_posts"],
                "json_bytes": entry["json_bytes"] - prev["json_bytes"],
                "thread_seconds": round(entry["thread_seconds"] - prev["thread_seconds"], 6),
                "failures": entry["failures"][len(prev["failures"]):][:5],  # first five messages
            }
    return {"seconds": seconds, "calls": calls, "posts": posts}


# ------------------------------------------------------------------------ bootstrap
def bootstrap(cfg: dict) -> None:
    """Prepare this interpreter and import the project.  Runs once in the parent and once
    in every worker process (the analogue of a Celery prefork worker booting)."""
    if _STATE:
        return
    start = time.perf_counter()
    run_dir = Path(cfg["run_dir"])
    for sub in ("cwd", "pycache", "tmp"):
        (run_dir / sub).mkdir(parents=True, exist_ok=True)
    # celery's Django fixup prepends os.getcwd() to sys.path: make that an empty directory.
    os.chdir(run_dir / "cwd")
    # Byte-code caches go here instead of into the clone.
    sys.pycache_prefix = str(run_dir / "pycache")
    os.environ.update(
        {
            "TMPDIR": str(run_dir / "tmp"),
            "DJANGO_SETTINGS_MODULE": "ic_bench_settings",
            "IC_BENCH_WORK": cfg["work"],
            "SOLR_BASE_URL": cfg["solr_url"],
            "MONGO_CONNECTION_STRING": cfg["mongo_url"],
            "FCDO_INSTANCE": "True" if cfg["fcdo"] else "False",
            "FRESH": "False",
            "THROTTLE_DATASET": "False",
            "DEBUG": "False",
            # direct_indexing/solr/bin/post looks at SOLR_JAVA_HOME, then JAVA_HOME.
            "SOLR_JAVA_HOME": cfg["post_java_home"],
            "JAVA_HOME": cfg["post_java_home"],
        }
    )
    if cfg.get("post_java_tool_options"):
        os.environ["JAVA_TOOL_OPTIONS"] = cfg["post_java_tool_options"]

    # iaticloud/settings.py calls load_dotenv(); the benchmark never reads dotenv files.
    import dotenv

    dotenv.load_dotenv = lambda *args, **kwargs: False

    for path in (str(HARNESS_DIR), cfg["src"]):
        if path not in sys.path:
            sys.path.append(path)

    import logging

    logging.basicConfig(
        filename=cfg["log_file"],
        level=getattr(logging, cfg["log_level"]),
        format="%(asctime)s %(process)d %(levelname)s %(message)s",
    )
    import warnings

    warnings.simplefilter("ignore", DeprecationWarning)  # urllib URLopener in direct_indexing.util

    from django.conf import settings

    import direct_indexing.custom_fields.custom_fields as cf
    import direct_indexing.custom_fields.models.currencies as cu
    import direct_indexing.metadata.util as mu
    import direct_indexing.processing.activity_subtypes as st
    import direct_indexing.processing.dataset as dp
    import direct_indexing.processing.fcdo_budget as fb
    import direct_indexing.util as du

    if cfg.get("chunk_threads"):
        # Deviation from the project default, only on request: index_all_chunks() builds a
        # bare ThreadPoolExecutor() (min(32, cpu_count + 4) threads, one post-tool JVM each).
        dp.ThreadPoolExecutor = functools.partial(dp.ThreadPoolExecutor, max_workers=cfg["chunk_threads"])

    timers = StageTimers()

    def record_posts(stage, fn, pooled_stage=None):
        @functools.wraps(fn)
        def recorded(url, json_path, remove=False):
            size = os.path.getsize(json_path) if os.path.exists(json_path) else None
            begin = time.perf_counter()
            result = fn(url, json_path, remove)
            elapsed = time.perf_counter() - begin
            on_main = threading.current_thread() is threading.main_thread()
            timers.add(stage if on_main or not pooled_stage else pooled_stage, elapsed)
            timers.post(url.rstrip("/").split("/")[-2], size, elapsed, result)
            return result

        return recorded

    # Solr posts: bundled post tool (one JVM per call, hard commit included).  Always recorded,
    # also with --no-instrument: the project drops the result of subtype chunk posts, so this
    # is the only place a failed chunk becomes visible.
    dp.index_to_core = record_posts("solr_post_activity_core", dp.index_to_core, "solr_post_subtype_chunks_thread_s")
    mu.index_to_core = record_posts("solr_post_dataset_core", mu.index_to_core)
    fb.index_to_core = record_posts("solr_post_fcdo_budget_core", fb.index_to_core)

    if cfg["instrument"]:
        # XML -> dict.
        dp.safe_parse = timers.wrap("xml_parse_defusedxml", dp.safe_parse)
        dp.ET = TimedNamespace(dp.ET, timers, {"tostring": "xml_tostring", "fromstring": "xml_fromstring"})
        dp.bf = TimedNamespace(dp.bf, timers, {"data": "badgerfish_to_dict"})
        # Cleaning.
        dp.recursive_attribute_cleaning = timers.wrap("clean_attributes", dp.recursive_attribute_cleaning)
        dp.clean_known_issues = timers.wrap("clean_known_issues", dp.clean_known_issues)
        # Enrichment.
        cf.add_all = timers.wrap("custom_fields_add_all", cf.add_all)
        cf.add_codelist_fields = timers.wrap("custom_fields.codelists", cf.add_codelist_fields)
        cf.currency_conversion = timers.wrap("custom_fields.currency_conversion", cf.currency_conversion)
        cf.currency_aggregation = timers.wrap("custom_fields.currency_aggregation_mongo", cf.currency_aggregation)
        # Subtype extraction and indexing, JSON serialisation.
        st.extract_all_subtypes = timers.wrap("extract_subtypes", st.extract_all_subtypes)
        dp.index_subtypes = timers.wrap("index_subtypes_wall", dp.index_subtypes)

        # Wall time per subtype core (the project indexes the subtypes one after another).
        chunks = dp.index_all_chunks

        async def timed_chunks(subtypes, subtype, json_path, solr_url):
            begin = time.perf_counter()
            try:
                return await chunks(subtypes, subtype, json_path, solr_url)
            finally:
                timers.add(f"index_chunks_wall.{subtype}", time.perf_counter() - begin)

        dp.index_all_chunks = timed_chunks
        dp.json = TimedNamespace(
            dp.json, timers, {"dump": ("json_dump_activity_file", "json_dump_subtype_chunks_thread_s")}
        )
        # Bookkeeping around them.
        cu.Currencies = timers.wrap("load_currencies_json", cu.Currencies)
        dp.get_dataset_version_validity = timers.wrap("version_check", dp.get_dataset_version_validity)
        dp.convert_and_save_xml_to_processed_json = timers.wrap(
            "convert_and_save_total", dp.convert_and_save_xml_to_processed_json
        )
        dp.index_dataset = timers.wrap("index_dataset_total", dp.index_dataset)
        dp._index_dataset_metadata_to_dataset_core = timers.wrap(
            "dataset_metadata_total", dp._index_dataset_metadata_to_dataset_core
        )

    _STATE.update(
        {
            "cfg": cfg,
            "settings": settings,
            "dp": dp,
            "du": du,
            "timers": timers,
            "bootstrap_seconds": time.perf_counter() - start,
        }
    )


# -------------------------------------------------------------------------- staging
def dataset_name(path: Path, taken: set[str]) -> str:
    base = re.sub(r"[^A-Za-z0-9_.-]+", "-", path.stem).strip("-") or "dataset"
    name, counter = base, 2
    while name in taken:
        name, counter = f"{base}-{counter}", counter + 1
    taken.add(name)
    return name


def stage_project(files: list[Path], org: str) -> list[dict]:
    """Stage with the project's own custom-dataset helpers (the code behind the admin task
    ``direct_indexing.tasks.index_custom_dataset``): copy the file, md5 it, count its
    activities, write the metadata JSON, then copy the custom tree into iati-data-main."""
    du = _STATE["du"]
    taken: set[str] = set()
    datasets = []
    for path in files:
        name = dataset_name(path, taken)
        meta = du.create_dataset_metadata(path.resolve().as_uri(), name, name, org)
        if isinstance(meta, str):
            raise RuntimeError(f"{path}: {meta}")
        # META_BASE is shallow-copied by the project, so detach before the next call.
        datasets.append(copy.deepcopy(meta))
    problem = du.copy_custom()
    if isinstance(problem, str):
        raise RuntimeError(problem)
    return datasets


def stage_plain(files: list[Path], org: str) -> list[dict]:
    """Stage without the project's md5-in-memory / activity-count parse: copy the file
    into the data-dump layout and fill the project's metadata template."""
    du, settings = _STATE["du"], _STATE["settings"]
    root = Path(settings.DATASET_PARENT_PATH) / "iati-data-main"
    (root / "data" / org).mkdir(parents=True, exist_ok=True)
    (root / "metadata" / org).mkdir(parents=True, exist_ok=True)
    taken: set[str] = set()
    datasets = []
    now = time.strftime("%Y-%m-%dT%H:%M:%S.000000")
    for path in files:
        name = dataset_name(path, taken)
        target = root / "data" / org / f"{name}.xml"
        digest = hashlib.md5()
        with open(path, "rb") as src, open(target, "wb") as dst:
            for block in iter(lambda: src.read(1 << 20), b""):
                digest.update(block)
                dst.write(block)
        md5 = digest.hexdigest()
        meta = copy.deepcopy(du.META_BASE)
        meta.update(
            {
                "id": f"zimmerman-custom-{md5}",
                "metadata_created": now,
                "metadata_modified": now,
                "title": name,
                "name": name,
                "iati_cloud_custom": True,
            }
        )
        meta["resources"][0].update(
            {
                "hash": md5,
                "metadata_modified": now,
                "url": path.resolve().as_uri(),
                "created": now,
                "package_id": f"zimmerman-custom-resource-package-id-{md5}",
                "id": f"zimmerman-custom-resource-id-{md5}",
            }
        )
        for extra in meta["extras"]:
            if extra["key"] == "data_updated":
                extra["value"] = now
        meta["organization"].update({"title": org, "created": now, "id": f"zimmerman-custom-{org}", "name": org})
        datasets.append(meta)
    return datasets


# ------------------------------------------------------------------------- indexing
def index_one(dataset: dict, update: bool) -> dict:
    dp, settings, timers = _STATE["dp"], _STATE["settings"], _STATE["timers"]
    xml_path = Path(settings.DATA_EXTRACTED_PATH) / dataset["organization"]["name"] / f"{dataset['name']}.xml"
    record = {
        "dataset": dataset["name"],
        "dataset_id": dataset["id"],
        "xml_bytes": xml_path.stat().st_size if xml_path.exists() else None,
        "pid": os.getpid(),
    }
    before = timers.snapshot()
    start = time.perf_counter()
    try:
        indexing_result, metadata_result, should_retry = dp.fun(copy.deepcopy(dataset), update=update, draft=False)
        record.update(
            {
                "indexing_result": str(indexing_result),
                "metadata_result": str(metadata_result),
                "should_retry": bool(should_retry),
                "ok": indexing_result == INDEX_SUCCESS and metadata_result == INDEX_SUCCESS,
            }
        )
    except Exception as exc:  # the Celery task would surface this as a task failure
        record.update({"ok": False, "exception": f"{type(exc).__name__}: {exc}"})
    record["fun_seconds"] = round(time.perf_counter() - start, 6)
    stages = _diff(timers.snapshot(), before)
    record["stage_seconds"] = stages["seconds"]
    record["stage_calls"] = stages["calls"]
    record["solr_posts"] = stages["posts"]
    if _STATE["cfg"]["instrument"]:
        record["wall_split"] = wall_split(stages["seconds"], record["fun_seconds"])
    if any(entry["failed_posts"] for entry in stages["posts"].values()):
        record["ok"] = False
    return record


WALL_SPLIT = {
    # Sequential, non-overlapping phases of one fun() call, in execution order.
    "load_currency_rates_json": ("load_currencies_json",),
    "xml_to_dict": ("xml_parse_defusedxml", "xml_tostring", "xml_fromstring", "badgerfish_to_dict"),
    "clean": ("clean_attributes", "clean_known_issues"),
    "enrich_custom_fields_incl_mongo": ("custom_fields_add_all",),
    "extract_subtypes": ("extract_subtypes",),
    "subtype_chunks_dump_post_commit": ("index_subtypes_wall",),
    "activity_json_dump": ("json_dump_activity_file",),
    "activity_post_commit": ("solr_post_activity_core",),
    "fcdo_budget": ("solr_post_fcdo_budget_core",),
    "dataset_metadata_post_commit": ("dataset_metadata_total",),
}


def wall_split(seconds: dict, fun_seconds: float) -> dict:
    split = {name: round(sum(seconds.get(stage, 0.0) for stage in stages), 6) for name, stages in WALL_SPLIT.items()}
    split["other"] = round(fun_seconds - sum(split.values()), 6)
    return split


def _worker_init(cfg: dict) -> None:
    bootstrap(cfg)


def _worker_index(args: tuple[dict, bool]) -> dict:
    dataset, update = args
    record = index_one(dataset, update)
    record["worker_bootstrap_seconds"] = round(_STATE["bootstrap_seconds"], 6)
    return record


def solr_counts(solr_url: str, cores: list[str]) -> dict:
    import requests

    counts = {}
    for core in cores:
        try:
            reply = requests.get(f"{solr_url}/{core}/select", params={"q": "*:*", "rows": 0, "wt": "json"}, timeout=60)
            counts[core] = reply.json()["response"]["numFound"]
        except Exception as exc:
            counts[core] = f"error: {exc}"
    return counts


CORES = [
    "activity", "budget", "budget_split_by_sector", "dataset", "fcdo_budget", "organisation",
    "publisher", "result", "transaction", "transaction_sdgs", "transaction_trimmed",
]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--input", action="append", required=True, type=Path,
                        help="XML file or directory of *.xml files (repeatable)")
    parser.add_argument("--org", default="local-bench", help="organisation/publisher folder name used for staging")
    parser.add_argument("--work", type=Path, default=IC_ROOT / "data" / "work",
                        help="DATASET_PARENT_PATH: staged XML and the JSON the pipeline generates live here")
    parser.add_argument("--run-dir", type=Path, default=IC_ROOT / "run" / "wrapper",
                        help="scratch for byte-code cache, cwd, tmp and the log file")
    parser.add_argument("--src", type=Path, default=IC_ROOT / "src", help="IATI.cloud clone")
    parser.add_argument("--solr-url", default=os.environ.get("IC_SOLR_URL", "http://127.0.0.1:18983/solr"))
    parser.add_argument("--mongo-url", default=os.environ.get("IC_MONGO_URL", "mongodb://127.0.0.1:27717"))
    parser.add_argument("--post-java-home", default=os.environ.get("IC_JRE11_HOME", str(IC_ROOT / "opt/jre11/Contents/Home")),
                        help="JAVA_HOME for the bundled Solr post tool (project Dockerfile: OpenJDK 11)")
    parser.add_argument("--post-java-tool-options", default="",
                        help="JAVA_TOOL_OPTIONS for the post tool JVMs, e.g. -XX:ActiveProcessorCount=1")
    parser.add_argument("--stage-mode", choices=("project", "plain"), default="project",
                        help="project: direct_indexing.util.create_dataset_metadata + copy_custom; "
                             "plain: wrapper copies the file and fills util.META_BASE")
    parser.add_argument("--keep-work", action="store_true", help="do not delete --work before staging")
    parser.add_argument("--clear", action="store_true",
                        help="run direct_indexing.direct_indexing.clear_indices() first (delete *:* on all 11 cores)")
    parser.add_argument("--update", action="store_true",
                        help="call fun(update=True): delete the dataset's previous documents by dataset.id first")
    parser.add_argument("--stable-ids", action="store_true",
                        help="identify each dataset by organisation and name, as the IATI Registry's stable "
                             "dataset id does. The project's custom-dataset helper derives the id from the "
                             "file's MD5, so a changed file would be added beside its old copy")
    parser.add_argument("--fcdo", action="store_true", help="FCDO_INSTANCE=True (json dumps, fcdo_budget core, no subtype cores)")
    parser.add_argument("--workers", type=int, default=1,
                        help="dataset-level process parallelism (stands in for celery --concurrency; compose default 12)")
    parser.add_argument("--chunk-threads", type=int, default=0,
                        help="cap the per-dataset thread pool that posts subtype chunks (0 = project default, "
                             "min(32, cpu_count + 4)); a deviation from the project, for equal-thread-budget runs")
    parser.add_argument("--no-instrument", dest="instrument", action="store_false",
                        help="no stage timers: only fun() wall time and the outcome/size/duration of each "
                             "Solr post are recorded")
    parser.add_argument("--log-level", default="WARNING", choices=("DEBUG", "INFO", "WARNING", "ERROR"),
                        help="root logger level (celery workers in docker-compose run at INFO)")
    parser.add_argument("--report", type=Path, help="write the JSON report here instead of stdout")
    args = parser.parse_args()
    # bootstrap() changes the working directory, so pin every path argument now.
    args.work, args.run_dir, args.src = args.work.resolve(), args.run_dir.resolve(), args.src.resolve()
    if args.report:
        args.report = args.report.resolve()

    files: list[Path] = []
    for item in args.input:
        item = item.resolve()
        files.extend(sorted(item.glob("*.xml")) if item.is_dir() else [item])
    if not files:
        parser.error("no XML files found")

    args.run_dir.mkdir(parents=True, exist_ok=True)
    cfg = {
        "src": str(args.src.resolve()),
        "work": str(args.work.resolve()),
        "run_dir": str(args.run_dir.resolve()),
        "solr_url": args.solr_url.rstrip("/"),
        "mongo_url": args.mongo_url,
        "fcdo": args.fcdo,
        "post_java_home": args.post_java_home,
        "post_java_tool_options": args.post_java_tool_options,
        "chunk_threads": args.chunk_threads,
        "instrument": args.instrument,
        "log_level": args.log_level,
        "log_file": str((args.run_dir / "index_local.log").resolve()),
    }
    if not args.keep_work and args.work.exists():
        shutil.rmtree(args.work)
    args.work.mkdir(parents=True, exist_ok=True)

    wall_start = time.perf_counter()
    bootstrap(cfg)
    report: dict = {
        "config": {key: value for key, value in cfg.items()},
        "python": sys.version.split()[0],
        "stage_mode": args.stage_mode,
        "workers": args.workers,
        "update": args.update,
        "input_files": len(files),
        "input_bytes": sum(path.stat().st_size for path in files),
        "wall_seconds": {"bootstrap_imports": round(_STATE["bootstrap_seconds"], 6)},
    }

    if args.clear:
        from direct_indexing import direct_indexing as di

        begin = time.perf_counter()
        di.clear_indices()
        report["wall_seconds"]["clear_indices"] = round(time.perf_counter() - begin, 6)

    begin = time.perf_counter()
    datasets = stage_project(files, args.org) if args.stage_mode == "project" else stage_plain(files, args.org)
    if args.stable_ids:
        for dataset in datasets:
            dataset["id"] = f"local-{args.org}-{dataset['name']}"
    report["stable_ids"] = args.stable_ids
    report["wall_seconds"]["stage_inputs"] = round(time.perf_counter() - begin, 6)

    begin = time.perf_counter()
    if args.workers <= 1:
        records = [index_one(dataset, args.update) for dataset in datasets]
    else:
        import multiprocessing

        with ProcessPoolExecutor(
            max_workers=args.workers,
            mp_context=multiprocessing.get_context("spawn"),
            initializer=_worker_init,
            initargs=(cfg,),
        ) as pool:
            records = list(pool.map(_worker_index, [(dataset, args.update) for dataset in datasets]))
    report["wall_seconds"]["index_all_datasets"] = round(time.perf_counter() - begin, 6)
    report["wall_seconds"]["total"] = round(time.perf_counter() - wall_start, 6)

    totals: dict[str, float] = defaultdict(float)
    for record in records:
        for stage, seconds in record.get("stage_seconds", {}).items():
            totals[stage] += seconds
    report["stage_seconds_total"] = {stage: round(seconds, 6) for stage, seconds in sorted(totals.items())}
    if args.instrument:
        # Summed over datasets: equals wall time only with --workers 1.
        report["wall_split_total"] = wall_split(totals, sum(record["fun_seconds"] for record in records))
    report["fun_seconds_total"] = round(sum(record["fun_seconds"] for record in records), 6)
    report["datasets"] = records
    report["solr_num_found"] = solr_counts(cfg["solr_url"], CORES)
    report["ok"] = all(record.get("ok") for record in records)

    text = json.dumps(report, indent=2, sort_keys=True)
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(text + "\n")
        print(json.dumps({"ok": report["ok"], "report": str(args.report), "wall_seconds": report["wall_seconds"],
                          "solr_num_found": report["solr_num_found"]}, indent=2))
    else:
        print(text)
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
