"""Build the README consumer against local paths and unpacked .crate files."""

import json
import os
import shutil
import subprocess
import tarfile
import tempfile
from pathlib import Path

from accessors import exercise
from release_check import review_archive
from workspace import COMMANDS, NOTICE_HASHES
from readme_check import run as run_readmes

root = Path(__file__).resolve().parents[1]


def cargo(*args, cwd=root):
    try:
        return subprocess.check_output(["cargo", *args], cwd=cwd, text=True)
    except subprocess.CalledProcessError as error:
        print(error.output)
        raise


def run(consumer, crates, packaged):
    # A standalone report-only consumer also exercises Serde feature unification.
    standalone=consumer.with_name(consumer.name+"-validator")
    (standalone/"src").mkdir(parents=True)
    (standalone/"Cargo.toml").write_text(f"""
[package]
name="validator-downstream"
version="0.0.0"
edition="2024"
[workspace]
[dependencies]
iati-validator={{path={json.dumps(str(crates["iati-validator"]))}}}
serde_json={{version="1",features=["raw_value","arbitrary_precision"]}}
""")
    shutil.copyfile(root/"scripts/validator_consumer.rs",standalone/"src/main.rs")
    shutil.copytree(crates["iati-validator"]/"tests/data",standalone/"data")
    assert "passed" in cargo("run","--quiet",cwd=standalone)
    assert "reqwest" not in cargo("tree","-e","normal",cwd=standalone)
    consumer.mkdir()
    (consumer / "src").mkdir()
    (consumer / "src/main.rs").write_text("""
use iati::{transform, xml};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for item in xml::open("activities.xml")? {
        let activity = item?;
        let totals = transform::native_totals(&activity)?;
        println!("{} {:?}", activity.iati_identifier, totals);
    }
    Ok(())
}
""")
    (consumer / "src/lib.rs").write_text("""
#[test]
fn identity() {
    use iati::{xml, transform, fx, CurrencyCode, TxType, Decimal};
    let a = xml::parse_activity(include_str!("../activities.xml")).unwrap();
    let mut fx = fx::FxTable::new();
    let usd = CurrencyCode::from("USD");
    fx.ncu_per_usd.insert(("EUR".into(), fx::YearMonth::new(2024,1).unwrap()), Decimal::from(2));
    let converted = fx::convert_activity(&a, &usd, &fx).unwrap();
    let r = transform::native_totals(&converted).unwrap();
    assert_eq!(r.total_for(TxType::Disbursement,&usd), Some(Decimal::from(5)));
}
""")
    (consumer / "activities.xml").write_text("""<iati-activity default-currency="EUR">
<iati-identifier>DEMO</iati-identifier>
<transaction><transaction-type code="3"/><transaction-date iso-date="2024-02-01"/>
<value value-date="2024-01-01">10</value></transaction></iati-activity>""")
    path = json.dumps(str(crates["iati-crates"]))
    toml = f"""[package]
name = "iati-consumer"
version = "0.0.0"
edition = "2024"
rust-version = "1.95"
[dependencies]
iati = {{ package = "iati-crates", path = {path}, features = ["fx"] }}
quick-xml = {{ version = "0.38.3", features = ["encoding"] }}
"""
    if packaged:
        toml += "[patch.crates-io]\n"
        for name in ["iati-types", "iati-transform", "iati-fx", "iati-xml"]:
            toml += f"{name} = {{ path = {json.dumps(str(crates[name]))} }}\n"
    (consumer / "Cargo.toml").write_text(toml)
    output = cargo("run", "--quiet", cwd=consumer)
    assert "DEMO" in output and "EUR" in output
    cargo("test", "--quiet", cwd=consumer)
    assert "iati-types" not in cargo("tree", "--duplicates", cwd=consumer)
    # Resolve the entire optional surface in an independent downstream graph.
    if packaged:
        for name in [
            "iati-json",
            "iati-bulk",
            "iati-arrow",
            "iati-schema",
            "iati-codelists",
            "iati-validator",
        ]:
            toml += f"{name} = {{ path = {json.dumps(str(crates[name]))} }}\n"
    (consumer / "Cargo.toml").write_text(
        toml.replace(
            'features = ["fx"]',
            'features = ["fx", "imf", "json", "bulk", "parquet", "serde", "legacy", "full-json", "datastore", "validation", "analytics", "finance", "quality", "validator-submit"]',
        )
    )
    shutil.copyfile(
        crates["iati-fx"] / "tests/data/imf-63.json", consumer / "imf-63.json"
    )
    shutil.copyfile(
        crates["iati-crates"] / "tests/data/rates.json", consumer / "rates.json"
    )
    shutil.copyfile(
        crates["iati-crates"] / "tests/data/full-activity.xml",
        consumer / "activity.xml",
    )
    shutil.copyfile(crates["iati-validator"]/"tests/data/published.json", consumer/"report.json")
    with (consumer / "src/lib.rs").open("a") as tests:
        tests.write("""
#[test]
fn reports_are_optional(){
    use iati::validator::{Policy,Detail,Published,Decision};
    let raw=include_bytes!("../report.json");
    let p=Published::parse(raw).unwrap();
    assert_eq!(p.report.detail(),Detail::Full);
    assert_eq!(p.decide(Policy::NoErrors),Decision::Fail);
    assert!(iati::arrow::quality::Tables::new(&[]).unwrap().records.num_rows()==0);
}
#[test]
fn model_and_labels(){
 use iati::{schema, codelists::{Code, Version, vocab},json::full};
 let source = include_bytes!("../activity.xml");
 let root=schema::parse(&source[..],Default::default()).unwrap();
 let a=root.child("iati-activity").unwrap();
 let json=full::encode(a).unwrap();
 let read=full::decode(&json,Default::default()).unwrap();
 let tx=iati::xml::from_schema(&read).unwrap();
 assert_eq!(tx.transactions.len(),2);
 assert_eq!(Code::<vocab::TransactionType>::new("3",Version::V203).label("en"),Some("Disbursement"));
 let b=iati::arrow::relational::Source{snapshot:"test",dataset:"example",ordinal:1}.tables(&read,"en").unwrap();
 assert_eq!(b.money.num_rows(),4);
}
#[test]
fn every_frozen_quote_matches_the_provider_response() {
    use iati::fx::{
        Snapshot, YearMonth,
        imf::{Mapping, decode},
    };
    let raw = include_bytes!("../imf-63.json");
    let assigned =
        [("CHN", "CNY"), ("GBR", "GBP"), ("NGA", "NGN")].map(|(area, currency)| Mapping {
            area: area.into(),
            currency: currency.into(),
            start: YearMonth::new(2016, 1).unwrap(),
            end: YearMonth::new(2021, 3).unwrap(),
        });
    let pinned = Snapshot::read(&include_bytes!("../rates.json")[..]).unwrap();
    let source = decode(raw, &assigned, pinned.mapping()).unwrap();
    assert_eq!(pinned.revision(), source.revision());
    assert!(pinned.observations().eq(source.observations()));
}
""")
    exercise(crates["iati-schema"], consumer)
    cargo("test", "--quiet", cwd=consumer)
    graph = json.loads(cargo("metadata", "--format-version", "1", cwd=consumer))
    for name in crates:
        if name in COMMANDS:
            continue  # A program is installed, never linked.
        instances = [p for p in graph["packages"] if p["name"] == name]
        assert (
            len(instances) == 1
            and Path(instances[0]["manifest_path"]).parent == crates[name]
        )
    print("Passed consumer:", consumer.name)


with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    meta = json.loads(
        cargo("metadata", "--locked", "--no-deps", "--format-version", "1")
    )
    target = Path(meta["target_directory"])
    os.environ["CARGO_TARGET_DIR"] = str(target)
    members = {p["name"]: p for p in meta["packages"]}
    # Every member is released: eleven libraries and the command.
    private = sorted(name for name, p in members.items() if p["publish"] == [])
    assert private == [], private
    packages = members
    assert len(packages) == 12 and COMMANDS <= packages.keys()
    graph = json.loads(
        cargo("metadata", "--locked", "--all-features", "--format-version", "1")
    )
    assert len([p for p in graph["packages"] if p["name"] == "iati-types"]) == 1
    local = {k: Path(p["manifest_path"]).parent for k, p in packages.items()}
    run(tmp / "local", local, False)
    run_readmes(local, packaged=False)
    # Cargo can reuse compiled dependencies from the temporary workspace
    # registry when a local package changes without a version bump.
    # Give each verification a new registry path and build directory.
    verify = tmp / "verification"
    os.environ["CARGO_TARGET_DIR"] = str(verify)
    cargo("package", "--locked", "--workspace", "--allow-dirty")
    # Keep this fresh target for the archive consumer and the extracted
    # workspace too. Cargo can reuse a test binary containing an earlier
    # temporary CARGO_MANIFEST_DIR even after that tree has disappeared.
    packaged = {}
    if {p.name for p in (verify / "package").glob("*.crate")} != {
        f"{name}-{p['version']}.crate" for name, p in packages.items()
    }:
        raise ValueError("Expected exactly one fresh archive per workspace package")
    for name, p in packages.items():
        folder = f"{name}-{p['version']}"
        digest = review_archive(verify / "package", p)
        print(f"Reviewed {name} sha256={digest}", flush=True)
        with tarfile.open(verify / "package" / (folder + ".crate")) as archive:
            archive.extractall(tmp, filter="data")
        packaged[name] = tmp / folder
        files = [Path(name) for name in [*NOTICE_HASHES, "README.md"]]
        for pattern in ("*.json", "*.tsv", "RULES.md", "COVERAGE.md", "build.rs"):
            files.extend(p.relative_to(local[name]) for p in local[name].glob(pattern))
        for area in ("src", "tests", "examples", "data", "tools", "samples"):
            files.extend(
                file.relative_to(local[name])
                for file in (local[name] / area).rglob("*")
                if file.is_file()
            )
        for file in files:
            assert (packaged[name] / file).read_bytes() == (
                local[name] / file
            ).read_bytes(), file
    run(tmp / "packaged", packaged, True)
    run_readmes(packaged, packaged=True)
    destination = target / "package"
    destination.mkdir(exist_ok=True)
    for archive in (verify / "package").glob("*.crate"):
        shutil.copyfile(archive, destination / archive.name)
    # Resolve the packaged manifests without any access to the source workspace.
    # Keep the two standalone consumers outside this synthetic workspace.
    manifest = (
        '[workspace]\nresolver = "3"\nmembers = '
        + json.dumps([p.name for p in packaged.values()])
        + "\n[patch.crates-io]\n"
    )
    for name, path in packaged.items():
        manifest += f"{name} = {{ path = {json.dumps(path.name)} }}\n"
    (tmp / "Cargo.toml").write_text(manifest)
    cargo("test", "--workspace", "--all-features", "--quiet", cwd=tmp)
    print("All extracted package tests passed")
