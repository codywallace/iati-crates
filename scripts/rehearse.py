"""Offline release rehearsal. Package one crate at a time in a disposable directory source."""

import hashlib
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path

import workspace
from dist import first_answer
from readme_check import example
from release_check import review_archive


def installed(tmp, cargo, name, version):
    """Install the exact candidate as a user would, then ask the first question offline."""
    home = tmp / f"client-{name}"
    desk = home / "desk"
    desk.mkdir(parents=True)
    # The packaged lockfile decides every dependency. Nothing comes from this checkout.
    cargo("install", "--frozen", "--root", home, "--version", f"={version}", name, cwd=desk)
    first_answer(home / "bin" / ("iati.exe" if os.name == "nt" else "iati"), desk, expected=version)


def rehearse(tmp):
    packages = workspace.metadata()
    workspace.render(packages, workspace.registry(), observed=workspace.snapshot())
    target = tmp / "target"
    directory = tmp / "vendor"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true")
    config = tmp / "source.toml"
    with config.open("xb") as output:
        subprocess.run(
            ["cargo", "vendor", "--frozen", "--versioned-dirs", directory],
            cwd=workspace.ROOT,
            env=env,
            stdout=output,
            check=True,
        )

    def cargo(*args, cwd=workspace.ROOT):
        subprocess.run(["cargo", "--config", config, *args], cwd=cwd, env=env, check=True)

    for name, tag, _ in workspace.release_plan(packages):
        package = packages[name]
        root = f"{name}-{package['version']}"
        unpacked = directory / root
        if unpacked.exists():
            raise ValueError(f"Unexpected pre-existing candidate {name}")
        # No sibling becomes available to later packages until this archive verifies.
        cargo("package", "--frozen", "--allow-dirty", "-p", name)
        digest = review_archive(target / "package", package)
        with tarfile.open(target / "package" / f"{root}.crate") as archive:
            archive.extractall(directory, filter="data")
        files = {
            file.relative_to(unpacked).as_posix(): hashlib.sha256(file.read_bytes()).hexdigest()
            for file in unpacked.rglob("*")
            if file.is_file()
        }
        (unpacked / ".cargo-checksum.json").write_text(
            json.dumps({"package": digest, "files": files})
        )

        if name in workspace.COMMANDS:
            installed(tmp, cargo, name, package["version"])
            print(f"Verified {tag} sha256={digest}", flush=True)
            continue
        # A new application with version requirements only, no dependency path or patch.
        client = tmp / f"client-{name}"
        (client / "src").mkdir(parents=True)
        deps, code = example(unpacked / "README.md", name)
        (client / "src/main.rs").write_text(code)
        manifest = [
            "[workspace]",
            "[package]",
            f'name = "client-{name}"',
            'version = "0.0.0"',
            'edition = "2024"',
            "publish = false",
            "[dependencies]",
        ]
        for alias, spec in deps.items():
            crate = spec["package"]
            version = packages[crate]["version"]
            manifest.append(f'{alias} = {{ package = "{crate}", version = "={version}" }}')
        (client / "Cargo.toml").write_text("\n".join(manifest) + "\n")
        if name in {"iati-schema", "iati-xml"}:
            fixture = "full-activity.xml" if name == "iati-schema" else "wwf.xml"
            shutil.copyfile(
                workspace.ROOT / "crates/iati-crates/tests/data" / fixture,
                client / "activities.xml",
            )
        cargo("generate-lockfile", "--offline", cwd=client)
        locked = tomllib.loads((client / "Cargo.lock").read_text())["package"]
        (record,) = [p for p in locked if p["name"] == name]
        if record.get("checksum") != digest:
            raise ValueError(f"{name}: exact candidate was not resolved")
        cargo("run", "--quiet", "--frozen", cwd=client)
        print(f"Verified {tag} sha256={digest}", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="iati-rehearsal-") as directory:
        rehearse(Path(directory))
