"""Cross-check the replay outcomes for documents larger than the 1 MiB sample."""

from concurrent.futures import ProcessPoolExecutor
from collections import Counter
from pathlib import Path
import argparse, json, hashlib, zipfile
from lxml import etree as ET


def scan(job):
    archive, version, root, name, revision, digest = job
    if archive not in archives:
        archives[archive] = zipfile.ZipFile(archive)
    if (version, root) not in schemas:
        schemas[version, root] = ET.XMLSchema(
            ET.parse(str(Path(revision) / (root + "-schema.xsd")))
        )
    data = archives[archive].read(name)
    if hashlib.sha256(data).hexdigest() != digest:
        raise RuntimeError("Member checksum mismatch")
    try:
        tree = ET.fromstring(
            data,
            ET.XMLParser(
                no_network=True,
                resolve_entities=False,
                load_dtd=False,
                remove_comments=True,
            ),
        )
        if tree.getroottree().docinfo.doctype:
            raise RuntimeError("Unexpected DTD")
        result = (
            "accepted" if schemas[version, root].validate(tree) else "schema-invalid"
        )
    except ET.XMLSyntaxError:
        result = "malformed"
    return version, result, hashlib.sha256(name.encode()).hexdigest()


schemas = {}
archives = {}
if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("archive")
    ap.add_argument("manifest")
    ap.add_argument("outcomes")
    ap.add_argument("schemas", nargs=3)
    ap.add_argument("--jobs", type=int, choices=[1, 2, 3, 4], default=2)
    args = ap.parse_args()
    audit = json.loads(Path(args.manifest).read_text())[0]
    with open(args.archive, "rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != audit["archive_sha256"]:
            raise ValueError("ZIP hash")
    pins = json.loads(
        (
            Path(__file__).resolve().parent.parent / "schema-lock.json"
        ).read_text()
    )
    paths = dict(zip(pins, args.schemas, strict=True))
    for v, path in paths.items():
        for k, h in pins[v]["sha256"].items():
            if hashlib.sha256((Path(path) / k).read_bytes()).hexdigest() != h:
                raise ValueError("schema hash")
    tasks = [
        (
            args.archive,
            i["version"],
            i["root"],
            i["member"],
            paths[i["version"]],
            i["sha256"],
        )
        for i in audit["outcomes"]
        if i["status"] == "Verified" and i["version"] in paths and i["bytes"] > 1 << 20
    ]
    tasks.sort(key=lambda t: t[3])
    counts = Counter()
    results = {}
    with ProcessPoolExecutor(args.jobs) as pool:
        for version, result, h in pool.map(scan, tasks):
            if h in results:
                raise ValueError("duplicate member")
            results[h] = (version, result)
            counts[version, result] += 1
            if len(results) % 250 == 0:
                print(len(results), "documents", flush=True)
    Path(args.outcomes).open("x").write(json.dumps(results, sort_keys=True))
    print("Independent XSD", counts, len(results))
