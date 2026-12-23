"""Offline tests for release archives and wheels. The programs are small synthetic images."""

import hashlib
import io
import struct
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

import dist

COMMIT = "0123456789abcdef0123456789abcdef01234567"
MARK = f" commit:{COMMIT} ".encode()


def elf(machine=62, interpreter=False, needs=0):
    count = 2 + interpreter
    dynamic = struct.pack("<2q", 1, 0) * needs + struct.pack("<2q", 0, 0)
    header = bytearray(64)
    header[:6] = b"\x7fELF\x02\x01"
    struct.pack_into("<H", header, 18, machine)
    struct.pack_into("<Q", header, 32, 64)
    struct.pack_into("<2H", header, 54, 56, count)
    segments = [
        struct.pack("<2I6Q", 1, 5, 0, 0, 0, 0, 0, 0),
        struct.pack("<2I6Q", 2, 6, 64 + 56 * count, 0, 0, len(dynamic), len(dynamic), 8),
    ]
    if interpreter:
        segments.append(struct.pack("<2I6Q", 3, 4, 0, 0, 0, 0, 0, 1))
    return bytes(header) + b"".join(segments) + dynamic + MARK


def macho(processor=0x0100000C, floor=(11, 0), libraries=("/usr/lib/libSystem.B.dylib",)):
    commands = [struct.pack("<6I", 0x32, 24, 1, floor[0] << 16 | floor[1] << 8, 0, 0)]
    for name in libraries:
        text = name.encode() + b"\0"
        text += b"\0" * (-len(text) % 8)
        commands.append(struct.pack("<6I", 0xC, 24 + len(text), 24, 0, 0, 0) + text)
    body = b"".join(commands)
    return struct.pack("<8I", 0xFEEDFACF, processor, 0, 2, len(commands), len(body), 0, 0) + body + MARK


def pe(names=("KERNEL32.dll", "bcryptprimitives.dll"), machine=0x8664):
    dos = bytearray(64)
    dos[:2] = b"MZ"
    struct.pack_into("<I", dos, 0x3C, 64)
    optional = bytearray(240)
    struct.pack_into("<H", optional, 0, 0x20B)
    struct.pack_into("<I", optional, 108, 16)
    table = bytearray(20 * (len(names) + 1))
    text = b""
    for index, name in enumerate(names):
        struct.pack_into("<5I", table, 20 * index, 0, 0, 0, 0x1000 + len(table) + len(text), 1)
        text += name.encode() + b"\0"
    struct.pack_into("<2I", optional, 112 + 8, 0x1000, len(table))
    data = bytes(table) + text
    section = struct.pack("<8s4I", b".idata", len(data), 0x1000, len(data), 512) + bytes(16)
    head = bytes(dos) + b"PE\0\0" + struct.pack("<2H3I2H", machine, 1, 0, 0, 0, 240, 0x22)
    head += bytes(optional) + section
    return head + bytes(512 - len(head)) + data + MARK


PROGRAMS = {
    "aarch64-apple-darwin": macho(),
    "x86_64-apple-darwin": macho(0x01000007, (10, 12)),
    "aarch64-unknown-linux-musl": elf(183),
    "x86_64-unknown-linux-musl": elf(62),
    "x86_64-pc-windows-msvc": pe(),
}


class Distribution(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.built = Path(directory.name) / "built"
        self.out = Path(directory.name) / "out"
        self.version = dist.version()

    def pack(self, target, program=None):
        self.built.mkdir(exist_ok=True)
        (self.built / dist.program_name(target)).write_bytes(program or PROGRAMS[target])
        return dist.pack(self.built, target, self.out)

    def release(self):
        for target in dist.TARGETS:
            self.pack(target)
        dist.wheels(self.out)
        dist.sums(self.out)

    def test_targets_are_the_released_set(self):
        self.assertEqual(set(dist.TARGETS), set(PROGRAMS))

    def test_a_program_for_another_machine_or_with_outside_libraries_is_refused(self):
        for target, program in PROGRAMS.items():
            dist.linked(target, program)
        bad = {
            "x86_64-unknown-linux-musl": [elf(183), elf(62, interpreter=True), elf(62, needs=1), b"MZ"],
            "aarch64-unknown-linux-musl": [elf(62), elf(183, needs=2)],
            "aarch64-apple-darwin": [
                macho(0x01000007),
                macho(libraries=("/usr/lib/libSystem.B.dylib", "/opt/homebrew/lib/libzstd.1.dylib")),
                macho(libraries=("@rpath/libstd.dylib",)),
                macho(libraries=()),
            ],
            "x86_64-apple-darwin": [macho()],
            "x86_64-pc-windows-msvc": [
                pe(machine=0xAA64),
                pe(("KERNEL32.dll", "VCRUNTIME140.dll")),
                pe(("api-ms-win-crt-runtime-l1-1-0.dll",)),
                pe(("ucrtbase.dll",)),
                pe(()),
                elf(),
            ],
        }
        for target, programs in bad.items():
            for index, program in enumerate(programs):
                with self.subTest(target=target, index=index), self.assertRaises(ValueError):
                    dist.linked(target, program)
        self.assertEqual(dist.pe(pe())[1], ["kernel32.dll", "bcryptprimitives.dll"])

    def test_wheel_platforms_follow_the_program(self):
        names = {t: dist.wheel_name(t, p) for t, p in PROGRAMS.items()}
        v = self.version
        self.assertEqual(names["aarch64-apple-darwin"], f"iati_cli-{v}-py3-none-macosx_11_0_arm64.whl")
        self.assertEqual(names["x86_64-apple-darwin"], f"iati_cli-{v}-py3-none-macosx_10_12_x86_64.whl")
        self.assertEqual(names["x86_64-pc-windows-msvc"], f"iati_cli-{v}-py3-none-win_amd64.whl")
        self.assertIn("manylinux_2_17_aarch64.manylinux2014_aarch64.musllinux_1_1_aarch64", names["aarch64-unknown-linux-musl"])
        # A program that needs a newer system must not be offered to an older one.
        newer = dist.wheel_name("aarch64-apple-darwin", macho(floor=(13, 3)))
        self.assertTrue(newer.endswith("macosx_13_3_arm64.whl"))

    def test_an_archive_holds_the_program_and_terms_and_packs_the_same_way_twice(self):
        for target, program in PROGRAMS.items():
            path = self.pack(target)
            first = path.read_bytes()
            self.assertEqual(self.pack(target).read_bytes(), first)
            self.assertEqual(dist.unpack(path, target), program)
            top = f"iati-{self.version}-{target}"
            if path.name.endswith(".zip"):
                with zipfile.ZipFile(path) as archive:
                    listed = {i.filename: (i.external_attr >> 16) & 0o777 for i in archive.infolist()}
            else:
                with tarfile.open(path) as archive:
                    listed = {i.name: i.mode for i in archive.getmembers()}
            self.assertEqual(
                listed,
                {
                    f"{top}/{dist.program_name(target)}": 0o755,
                    f"{top}/LICENSE": 0o644,
                    f"{top}/THIRD-PARTY-NOTICES.md": 0o644,
                    f"{top}/README.md": 0o644,
                },
            )

    def test_an_altered_archive_is_refused(self):
        target = "x86_64-unknown-linux-musl"
        path = self.pack(target)
        files = dist.members(target, PROGRAMS[target])
        for change in (
            files + [(f"iati-{self.version}-{target}/extra.sh", b"", 0o755)],
            files[:-1],
            [(n, d + b"0" if n.endswith("LICENSE") else d, m) for n, d, m in files],
            [(n, d, 0o644) for n, d, m in files],
            [(n.replace("iati-", "other-"), d, m) for n, d, m in files],
        ):
            path.write_bytes(dist.tarred(change))
            with self.assertRaises(ValueError):
                dist.unpack(path, target)

    def test_a_wheel_holds_the_archive_program_with_a_valid_record(self):
        self.release()
        for target, program in PROGRAMS.items():
            with zipfile.ZipFile(self.out / dist.wheel_name(target, program)) as wheel:
                base = f"iati_cli-{self.version}"
                script = f"{base}.data/scripts/{dist.program_name(target)}"
                self.assertEqual(wheel.read(script), program)
                self.assertEqual((wheel.getinfo(script).external_attr >> 16) & 0o777, 0o755)
                record = wheel.read(f"{base}.dist-info/RECORD").decode().splitlines()
                self.assertEqual(record[-1], f"{base}.dist-info/RECORD,,")
                self.assertEqual(len(record), len(wheel.namelist()))
                for line in record[:-1]:
                    name, digest, size = line.split(",")
                    data = wheel.read(name)
                    self.assertEqual(digest, "sha256=" + dist.record_digest(data))
                    self.assertEqual(int(size), len(data))
                metadata = wheel.read(f"{base}.dist-info/METADATA").decode()
                self.assertIn(f"Name: iati-cli\nVersion: {self.version}\n", metadata)
                self.assertIn("License-Expression: AGPL-3.0-only\n", metadata)
                self.assertEqual(
                    wheel.read(f"{base}.dist-info/licenses/LICENSE"), (dist.PACKAGE / "LICENSE").read_bytes()
                )
                tags = [l for l in wheel.read(f"{base}.dist-info/WHEEL").decode().splitlines() if l.startswith("Tag")]
                self.assertEqual(tags, [f"Tag: py3-none-{p}" for p in dist.platforms(target, program)])

    def test_a_complete_set_verifies_and_every_change_is_noticed(self):
        self.release()
        dist.verify(self.out)
        dist.verify(self.out, COMMIT)
        with self.assertRaisesRegex(ValueError, "not built from"):
            dist.verify(self.out, "f" * 40)
        sums = self.out / "SHA256SUMS"
        lines = sums.read_text().splitlines()
        self.assertEqual(len(lines), 10)
        for line in lines:
            digest, name = line.split("  ")
            self.assertEqual(digest, hashlib.sha256((self.out / name).read_bytes()).hexdigest())
        target = "x86_64-pc-windows-msvc"
        archive = self.out / dist.archive_name(target)
        wheel = self.out / dist.wheel_name(target, PROGRAMS[target])

        def changed(path, data, pattern):
            saved = path.read_bytes() if path.exists() else None
            path.write_bytes(data)
            with self.subTest(path=path.name, pattern=pattern), self.assertRaisesRegex(ValueError, pattern):
                dist.verify(self.out)
            path.unlink() if saved is None else path.write_bytes(saved)

        changed(self.out / "notes.txt", b"", "unexpected or missing")
        changed(sums, sums.read_bytes().replace(b"0", b"1", 1), "does not describe")
        other = pe(("KERNEL32.dll",))
        changed(wheel, dist.zipped(dist.wheel_files(target, other)), "does not describe")
        # The checksums can be regenerated by anyone. The contents still have to agree.
        wheel.write_bytes(dist.zipped(dist.wheel_files(target, other)))
        sums.write_text("".join(
            f"{hashlib.sha256((self.out / n).read_bytes()).hexdigest()}  {n}\n"
            for n in sorted(p.name for p in self.out.iterdir() if p.name != "SHA256SUMS")
        ))
        with self.assertRaisesRegex(ValueError, "not the wheel of"):
            dist.verify(self.out)
        archive.unlink()
        with self.assertRaises(OSError):
            dist.verify(self.out)

    def test_sums_refuse_an_incomplete_set(self):
        self.pack("x86_64-unknown-linux-musl")
        with self.assertRaises(OSError):
            dist.sums(self.out)


if __name__ == "__main__":
    unittest.main(buffer=True)
