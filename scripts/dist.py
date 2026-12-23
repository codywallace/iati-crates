"""Package and check the `iati` executables of one revision. Standard library only.

check DIR --target T    inspect how the built program is linked, then run it
pack DIR --target T     write the archive a release carries into --out
wheels OUT              wrap the program of every archive in a Python wheel
sums OUT                write SHA256SUMS for the archives and wheels
verify OUT              check a complete set, for example after downloading it
version                 print the version these files carry

Nothing here publishes. A release is uploaded by its owner after `verify` passes.
"""

import argparse
import base64
import gzip
import hashlib
import io
import os
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = ROOT / "crates/iati-cli"
NOTICES = ("LICENSE", "THIRD-PARTY-NOTICES.md")
# Target -> (archive suffix, wheel platforms). macOS platforms come from the program itself.
TARGETS = {
    "aarch64-apple-darwin": (".tar.gz", None),
    "x86_64-apple-darwin": (".tar.gz", None),
    "aarch64-unknown-linux-musl": (
        ".tar.gz",
        ("manylinux_2_17_aarch64", "manylinux2014_aarch64", "musllinux_1_1_aarch64"),
    ),
    "x86_64-unknown-linux-musl": (
        ".tar.gz",
        ("manylinux_2_17_x86_64", "manylinux2014_x86_64", "musllinux_1_1_x86_64"),
    ),
    "x86_64-pc-windows-msvc": (".zip", ("win_amd64",)),
}
# Disbursements in the sample the command writes: period, currency, transactions, amount.
# scripts/engines.py derives the same rows from the sample's XML without this program.
FIRST_ANSWER = (
    "type,period,currency,transactions,amount\n"
    "3,2017,CNY,2,350070\n3,2017,GBP,1,800\n3,2019,USD,1,75\n3,2020,GBP,2,200\n3,2020,USD,3,460\n"
)
STAMP = (1980, 1, 1, 0, 0, 0)  # One fixed time, so that the same input gives the same file.
EPOCH = 315532800
# A C runtime that Windows does not ship. The program must carry its own.
RUNTIME = ("vcruntime", "msvcp", "msvcr", "ucrtbase", "api-ms-win-crt-")


def version():
    return tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def program_name(target):
    return "iati.exe" if "windows" in target else "iati"


def stem(target):
    return f"iati-{version()}-{target}"


def archive_name(target):
    return stem(target) + TARGETS[target][0]


def members(target, program):
    """Everything an archive holds, in order: the program, the terms and the guide."""
    top = stem(target)
    files = [(f"{top}/{program_name(target)}", program, 0o755)]
    files += [(f"{top}/{name}", (PACKAGE / name).read_bytes(), 0o644) for name in NOTICES]
    files.append((f"{top}/README.md", (PACKAGE / "README.md").read_bytes(), 0o644))
    return files


def zipped(files):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, data, mode in files:
            info = zipfile.ZipInfo(name, STAMP)
            info.create_system = 3  # Unix, so that the mode below is honoured.
            info.external_attr = (0o100000 | mode) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, data, compresslevel=9)
    return buffer.getvalue()


def tarred(files):
    buffer = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=buffer, compresslevel=9, mtime=0) as packed:
        with tarfile.open(fileobj=packed, mode="w", format=tarfile.PAX_FORMAT) as archive:
            for name, data, mode in files:
                info = tarfile.TarInfo(name)
                info.size, info.mode, info.mtime = len(data), mode, EPOCH
                archive.addfile(info, io.BytesIO(data))
    return buffer.getvalue()


def pack(directory, target, out):
    program = (directory / program_name(target)).read_bytes()
    linked(target, program)
    files = members(target, program)
    data = zipped(files) if TARGETS[target][0] == ".zip" else tarred(files)
    out.mkdir(parents=True, exist_ok=True)
    path = out / archive_name(target)
    path.write_bytes(data)
    print(f"{sha256(data)}  {path.name}")
    return path


def unpack(path, target):
    """The reviewed members of one archive. Anything else in it is an error."""
    data = path.read_bytes()
    found = {}
    if path.name.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for info in archive.infolist():
                found[info.filename] = (archive.read(info), (info.external_attr >> 16) & 0o777)
    else:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            for info in archive.getmembers():
                if not info.isfile():
                    raise ValueError(f"{path.name}: {info.name} is not a regular file")
                found[info.name] = (archive.extractfile(info).read(), info.mode & 0o777)
    program = found.get(f"{stem(target)}/{program_name(target)}", (b"", 0))[0]
    expected = {name: (content, mode) for name, content, mode in members(target, program)}
    if found != expected:
        raise ValueError(f"{path.name}: contents differ from the program, terms and guide")
    return program


# How each program is linked. A release must run on a machine with nothing else installed.


def elf(data):
    """(machine, has an interpreter, shared libraries needed) of a 64-bit ELF program."""
    if data[:6] != b"\x7fELF\x02\x01":
        raise ValueError("not a 64-bit little-endian ELF program")
    (machine,) = struct.unpack_from("<H", data, 18)
    (table,) = struct.unpack_from("<Q", data, 32)
    size, count = struct.unpack_from("<2H", data, 54)
    interpreter, needed = False, 0
    for index in range(count):
        kind, _, offset, _, _, length = struct.unpack_from("<2I4Q", data, table + index * size)
        interpreter |= kind == 3
        if kind == 2:  # The dynamic section. A static program may have one with no needs.
            for at in range(offset, offset + length, 16):
                (tag,) = struct.unpack_from("<q", data, at)
                if tag == 0:
                    break
                needed += tag == 1
    return machine, interpreter, needed


def macho(data):
    """(processor, oldest macOS as a pair, libraries) of a 64-bit Mach-O program."""
    magic, processor, _, _, count = struct.unpack_from("<5I", data)
    if magic != 0xFEEDFACF:
        raise ValueError("not a 64-bit Mach-O program")
    at, floor, libraries = 32, None, []
    for _ in range(count):
        command, size = struct.unpack_from("<2I", data, at)
        if command == 0x32:  # Build version: platform, oldest system, kit.
            platform, oldest = struct.unpack_from("<2I", data, at + 8)
            if platform != 1:
                raise ValueError("not built for macOS")
            floor = (oldest >> 16, (oldest >> 8) & 0xFF)
        elif command == 0x24:  # The older form of the same statement.
            (oldest,) = struct.unpack_from("<I", data, at + 8)
            floor = (oldest >> 16, (oldest >> 8) & 0xFF)
        elif command in (0xC, 0x80000018, 0x8000001F):  # A library, weak or re-exported.
            (offset,) = struct.unpack_from("<I", data, at + 8)
            start = at + offset
            libraries.append(data[start : data.index(b"\0", start)].decode())
        at += size
    if floor is None:
        raise ValueError("no oldest macOS version recorded")
    return processor, floor, libraries


def pe(data):
    """(machine, imported libraries in lower case) of a 64-bit Windows program."""
    (at,) = struct.unpack_from("<I", data, 0x3C)
    if data[:2] != b"MZ" or data[at : at + 4] != b"PE\0\0":
        raise ValueError("not a Windows program")
    machine, sections, _, _, _, extent, _ = struct.unpack_from("<2H3I2H", data, at + 4)
    optional = at + 24
    if struct.unpack_from("<H", data, optional)[0] != 0x20B:
        raise ValueError("not a 64-bit Windows program")
    (imports,) = struct.unpack_from("<I", data, optional + 112 + 8)
    spans = [struct.unpack_from("<4I", data, optional + extent + 40 * i + 8) for i in range(sections)]

    def offset(address):
        for virtual_size, start, raw_size, raw in spans:
            if start <= address < start + max(virtual_size, raw_size):
                return raw + address - start
        raise ValueError("an address outside every section")

    names = []
    entry = offset(imports) if imports else None
    while entry is not None:
        fields = struct.unpack_from("<5I", data, entry)
        if not any(fields):
            break
        start = offset(fields[3])
        names.append(data[start : data.index(b"\0", start)].decode("ascii").lower())
        entry += 20
    return machine, names


def linked(target, program):
    """Refuse a program for another machine or one that needs more than the system."""
    if "linux" in target:
        machine, interpreter, needed = elf(program)
        if machine != {"x86_64": 62, "aarch64": 183}[target.split("-")[0]]:
            raise ValueError(f"{target}: built for another processor")
        if interpreter or needed:
            raise ValueError(f"{target}: not statically linked")
    elif "apple" in target:
        processor, _, libraries = macho(program)
        if processor != {"x86_64": 0x01000007, "aarch64": 0x0100000C}[target.split("-")[0]]:
            raise ValueError(f"{target}: built for another processor")
        extra = [n for n in libraries if not n.startswith(("/usr/lib/", "/System/Library/"))]
        if extra or not libraries:
            raise ValueError(f"{target}: links {extra or 'nothing'} beyond the system")
    else:
        machine, names = pe(program)
        if machine != 0x8664:
            raise ValueError(f"{target}: built for another processor")
        extra = [n for n in names if n.startswith(RUNTIME)]
        if extra or not names:
            raise ValueError(f"{target}: needs a C runtime that Windows does not ship: {extra}")


def platforms(target, program):
    fixed = TARGETS[target][1]
    if fixed:
        return fixed
    _, (major, minor), _ = macho(program)
    return (f"macosx_{major}_{minor}_{'arm64' if target.startswith('aarch64') else 'x86_64'}",)


# Python wheels. Each holds the same program as its archive and no Python code.


def wheel_name(target, program):
    return f"iati_cli-{version()}-py3-none-{'.'.join(platforms(target, program))}.whl"


def record_digest(data):
    return base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()


def wheel_files(target, program):
    base = f"iati_cli-{version()}"
    info = f"{base}.dist-info"
    manifest = tomllib.loads((PACKAGE / "Cargo.toml").read_text())["package"]
    metadata = (
        "Metadata-Version: 2.4\n"
        "Name: iati-cli\n"
        f"Version: {version()}\n"
        f"Summary: {manifest['description']}\n"
        "License-Expression: AGPL-3.0-only\n"
        + "".join(f"License-File: {name}\n" for name in NOTICES)
        + "Requires-Python: >=3.8\n"
        "Project-URL: Repository, https://github.com/codywallace/iati-crates\n"
        "Description-Content-Type: text/markdown\n\n"
        "The `iati` command of IATI Crates as a Python wheel. It holds the same executable as "
        "the release archive for this platform and no Python code. The guide is at "
        "https://github.com/codywallace/iati-crates/tree/main/crates/iati-cli.\n"
    )
    tags = "".join(f"Tag: py3-none-{p}\n" for p in platforms(target, program))
    files = [
        (f"{base}.data/scripts/{program_name(target)}", program, 0o755),
        (f"{info}/METADATA", metadata.encode(), 0o644),
        (
            f"{info}/WHEEL",
            f"Wheel-Version: 1.0\nGenerator: iati-crates dist.py\nRoot-Is-Purelib: false\n{tags}".encode(),
            0o644,
        ),
    ]
    files += [(f"{info}/licenses/{n}", (PACKAGE / n).read_bytes(), 0o644) for n in NOTICES]
    rows = [f"{name},sha256={record_digest(data)},{len(data)}\n" for name, data, _ in files]
    files.append((f"{info}/RECORD", "".join(rows + [f"{info}/RECORD,,\n"]).encode(), 0o644))
    return files


def wheels(out):
    for target in TARGETS:
        program = unpack(out / archive_name(target), target)
        path = out / wheel_name(target, program)
        path.write_bytes(zipped(wheel_files(target, program)))
        print(f"{sha256(path.read_bytes())}  {path.name}")


def released(out):
    """The files of a release set, by name: one archive and one wheel for each target."""
    files = {}
    for target in TARGETS:
        program = unpack(out / archive_name(target), target)
        linked(target, program)
        files[archive_name(target)] = program
        files[wheel_name(target, program)] = program
    return files


def sums(out):
    lines = [f"{sha256((out / name).read_bytes())}  {name}\n" for name in sorted(released(out))]
    (out / "SHA256SUMS").write_text("".join(lines), newline="\n")
    sys.stdout.write("".join(lines))


def verify(out, commit=None):
    files = released(out)
    present = {p.name for p in out.iterdir()}
    if present != files.keys() | {"SHA256SUMS"}:
        raise ValueError(f"unexpected or missing files: {sorted(present ^ (files.keys() | {'SHA256SUMS'}))}")
    listed = dict(reversed(line.split("  ")) for line in (out / "SHA256SUMS").read_text().splitlines())
    if listed != {name: sha256((out / name).read_bytes()) for name in files}:
        raise ValueError("SHA256SUMS does not describe these files")
    for target in TARGETS:
        program = files[archive_name(target)]
        name = wheel_name(target, program)
        # A wheel holds the archive's program and the same terms. Nothing else may ride along.
        with zipfile.ZipFile(out / name) as archive:
            held = [(i.filename, archive.read(i), (i.external_attr >> 16) & 0o777) for i in archive.infolist()]
        if held != wheel_files(target, program):
            raise ValueError(f"{name} is not the wheel of {archive_name(target)}")
        if commit and f"commit:{commit}".encode() not in program:
            raise ValueError(f"{archive_name(target)} was not built from {commit}")
    print(f"Verified {len(files)} files for {len(TARGETS)} targets" + (f" from {commit}" if commit else ""))


# The first question, asked of a real program in an empty directory.


def first_answer(program, desk, expected=None, commit=None):
    """Run the documented first steps and compare the answer with independent figures."""
    keep = ("SYSTEMROOT", "SystemRoot", "TEMP", "TMP", "TMPDIR")
    env = {k: os.environ[k] for k in keep if k in os.environ} | {"PATH": os.defpath}

    def run(*arguments):
        result = subprocess.run(
            [str(program), *arguments], cwd=desk, env=env, check=True, capture_output=True, text=True
        )
        return result.stdout

    reported = run("--version").strip()
    wanted = f"iati {expected or version()} (" + (f"commit:{commit})" if commit else "")
    if not reported.startswith(wanted) or (commit and reported != wanted):
        raise ValueError(f"the program reports {reported!r}, expected {wanted!r}")
    run("sample", "demo")
    if run("totals", "demo", "--type", "3", "--format", "csv") != FIRST_ANSWER:
        raise ValueError("the program gave an unexpected first answer")
    run("export", "demo", "--out", "iati-data", "--quiet")
    run("verify", "iati-data")
    before = (desk / "iati-data/manifest.json").read_bytes()
    run("export", "demo", "--out", "iati-data", "--quiet")
    if (desk / "iati-data/manifest.json").read_bytes() != before:
        raise ValueError("a repeated export changed the manifest")
    listed = run("files", "iati-data", "transactions").splitlines()
    if not listed or not all(Path(line).is_file() for line in listed):
        raise ValueError("the listed files of the export are not all present")
    return reported


def check(directory, target, commit):
    program = directory / program_name(target)
    linked(target, program.read_bytes())
    with tempfile.TemporaryDirectory() as desk:
        print(first_answer(program.resolve(), Path(desk), commit=commit))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("action", choices=["check", "pack", "wheels", "sums", "verify", "version"])
    parser.add_argument("directory", type=Path, nargs="?")
    parser.add_argument("--target", choices=sorted(TARGETS))
    parser.add_argument("--out", type=Path, default=ROOT / "target/release-files")
    parser.add_argument("--commit", help="the 40-character revision the programs must report")
    args = parser.parse_args()
    if args.action == "version":
        print(version())
        return
    if args.directory is None:
        parser.error("a directory is required")
    if args.action in ("check", "pack") and not args.target:
        parser.error("--target is required")
    if args.action == "check":
        check(args.directory, args.target, args.commit)
    elif args.action == "pack":
        pack(args.directory, args.target, args.out)
    elif args.action == "wheels":
        wheels(args.directory)
    elif args.action == "sums":
        sums(args.directory)
    else:
        verify(args.directory, args.commit)


if __name__ == "__main__":
    main()
