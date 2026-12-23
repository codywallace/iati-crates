#!/usr/bin/env python
"""Run CDFD's flattening stage (the work behind `flask process`) on local XML, with phase timings.

`flask process` is exactly (data-backend iatidatacube/import_data.py:499-503):

    os.makedirs('output/csv/', exist_ok=True)
    iatiflattener.FlattenIATIData(refresh_rates=True, langs=['en', 'fr', 'es', 'pt'])

This wrapper calls the same class with the same langs, but
  * points it at an explicit registry dir  (iatikitcache_dir=...; layout data/<publisher>/*.xml),
  * points it at an explicit output dir    (output=...),
  * by default serves codelists/rates from a pinned local mirror (--refdata) instead of the network,
  * splits the constructor's work in two so set-up and XML processing can be timed separately:
        FlattenIATIData(..., run_publishers=False)   -> codelists, rates, ~2k empty CSVs
        flattener.run_for_publishers()               -> parse + flatten + write rows
    (these are the two halves of FlattenIATIData.__init__, iatiflattener/__init__.py:236-249).

No file in the cloned repositories is modified and no method body is replaced; the only
instrumentation is an instance-level pass-through around process_package() that records wall time
and any exception per package (the tool itself swallows per-package exceptions and continues).

    python -I cdfd_flatten_local.py --registry REG --output OUT --refdata REF [--langs en,fr,es,pt]
                                    [--refresh-rates] [--online] [--summary FILE.json]
"""
import argparse
import csv
import json
import os
import resource
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)  # harness dir only (script is run with -I, so cwd is not on sys.path)

T0 = time.perf_counter()


def rss_mb():
    # ru_maxrss is bytes on macOS, kilobytes on Linux
    v = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    return round(v / (1024.0 * 1024.0) if sys.platform == "darwin" else v / 1024.0, 1)


def count_rows(path):
    with open(path, newline="") as fh:
        return max(sum(1 for _ in csv.reader(fh)) - 1, 0)


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--registry", required=True, help="dir containing data/<publisher>/*.xml")
    ap.add_argument("--output", required=True, help="output dir (csv/ is created inside)")
    ap.add_argument("--refdata", help="mirror written by fetch_refdata.sh (required unless --online)")
    ap.add_argument("--online", action="store_true", help="let the tool fetch codelists/rates itself")
    ap.add_argument("--refresh-rates", action="store_true",
                    help="as production: (re)write the rates CSV via requests.get before loading it")
    ap.add_argument("--rates-file", help="rates CSV to load/write (default: mirror copy, or OUT/../rates.csv with --refresh-rates)")
    ap.add_argument("--langs", default="en,fr,es,pt", help="backend default: en,fr,es,pt")
    ap.add_argument("--summary", help="write a JSON summary here")
    ap.add_argument("--no-census", action="store_true",
                    help="skip the post-run row count of the output CSVs (use when timing the whole process externally)")
    args = ap.parse_args(argv)

    registry = os.path.abspath(args.registry)
    output = os.path.abspath(args.output)
    langs = [x for x in args.langs.split(",") if x]
    if not os.path.isdir(os.path.join(registry, "data")):
        sys.exit("no data/ directory under %s" % registry)

    request_log = []
    if not args.online:
        if not args.refdata:
            sys.exit("--refdata is required unless --online")
        import offline_requests
        request_log = offline_requests.install(args.refdata)

    mirror_rates = None
    if args.refdata:
        mirror_rates = os.path.join(os.path.abspath(args.refdata), "codeforiati.org",
                                    "imf-exchangerates", "imf_exchangerates.csv")
    if args.rates_file:
        rates_file = os.path.abspath(args.rates_file)
    elif args.refresh_rates:
        rates_file = os.path.join(os.path.dirname(output), "rates.csv")
    else:
        rates_file = mirror_rates
    if not args.refresh_rates and not (rates_file and os.path.isfile(rates_file)):
        sys.exit("rates file %r not found (use --refresh-rates or --rates-file)" % rates_file)

    t = time.perf_counter()
    import warnings
    warnings.simplefilter("ignore")  # exchangerates opens the CSV with mode 'rU' (DeprecationWarning)
    import iatiflattener
    from lxml import etree
    t_import = time.perf_counter() - t
    rss_after_import = rss_mb()

    # ---- phase 1: set-up (codelists, exchange rates, empty per-country / per-publisher CSVs)
    t = time.perf_counter()
    flattener = iatiflattener.FlattenIATIData(
        refresh_rates=args.refresh_rates,
        iatikitcache_dir=registry,
        output=output,
        publishers=None,
        langs=langs,
        run_publishers=False,
        exchange_rates_filename=rates_file,
    )
    t_setup = time.perf_counter() - t
    rss_after_setup = rss_mb()

    # ---- phase 2: what __init__ does next when run_publishers is True (__init__.py:243-249)
    packages = []
    original = flattener.process_package

    def timed_process_package(publisher, package, root_dir):
        rec = {"publisher": publisher, "package": package,
               "bytes": os.path.getsize(os.path.join(root_dir, package)), "exception": None}
        t1 = time.perf_counter()
        try:
            return original(publisher, package, root_dir)
        except Exception as exc:          # re-raised: the tool's own handler prints and continues
            rec["exception"] = repr(exc)
            raise
        finally:
            rec["seconds"] = round(time.perf_counter() - t1, 6)
            packages.append(rec)

    flattener.process_package = timed_process_package
    flattener.publishers = os.listdir(os.path.join(registry, "data"))
    flattener.publishers.sort()
    t = time.perf_counter()
    flattener.run_for_publishers()
    t_process = time.perf_counter() - t
    rss_after_process = rss_mb()

    # ---- output census (not part of the tool; excluded from the stage timings above)
    csv_dir = os.path.join(output, "csv")
    files = {"transaction": {}, "budget": {}, "activities": {}}
    n_files = 0
    act_dir = os.path.join(csv_dir, "activities")
    n_act_files = 0
    if not args.no_census:
        for name in sorted(os.listdir(csv_dir)):
            path = os.path.join(csv_dir, name)
            if os.path.isfile(path) and name.endswith(".csv"):
                n_files += 1
                kind, code = name[:-4].split("-", 1)
                rows = count_rows(path)
                if rows:
                    files[kind][code] = rows
        for name in sorted(os.listdir(act_dir)):
            n_act_files += 1
            rows = count_rows(os.path.join(act_dir, name))
            if rows:
                files["activities"][name[:-4]] = rows

    summary = {
        "tool": {"iatiflattener": getattr(iatiflattener, "__file__", None),
                 "python": sys.version.split()[0],
                 "lxml": ".".join(map(str, etree.LXML_VERSION)),
                 "libxml2": ".".join(map(str, etree.LIBXML_VERSION))},
        "args": {"registry": registry, "output": output, "langs": langs, "online": args.online,
                 "refresh_rates": args.refresh_rates, "rates_file": rates_file},
        "seconds": {"import_modules": round(t_import, 4), "setup": round(t_setup, 4),
                    "process_publishers": round(t_process, 4),
                    "total_wall_in_process": round(time.perf_counter() - T0, 4)},
        "peak_rss_mb": {"after_import": rss_after_import, "after_setup": rss_after_setup,
                        "after_process": rss_after_process},
        "input": {"packages": len(packages), "bytes": sum(p["bytes"] for p in packages),
                  "packages_with_exception": [p for p in packages if p["exception"]]},
        "packages": packages,
        "output": {"csv_files_in_csv_dir": n_files, "activity_csv_files": n_act_files,
                   "rows": {k: sum(v.values()) for k, v in files.items()},
                   "non_empty_files": files},
        "http_requests_served_from_mirror": [u for (u, _p, _b) in request_log],
    }
    text = json.dumps(summary, indent=1, sort_keys=True)
    if args.summary:
        with open(args.summary, "w") as fh:
            fh.write(text + "\n")
    print("=== cdfd_flatten_local summary ===")
    brief = dict(summary)
    brief.pop("packages")
    print(json.dumps(brief, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
