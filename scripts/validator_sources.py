"""Prepare a private JS rules oracle from checksummed archives without npm lifecycle scripts."""

import base64
import hashlib
import json
import subprocess
import tarfile

VALIDATOR = "9eb481d4d56e3196f1845e562941b91ffe9b2f67"
XPATH = "a1997c9b2cf45357c6372a49499007880cb19acb"


def prepare(base, scratch, fetch):
    def install(url, name, dest, checksum, algo="sha256"):
        blob = base / name
        if fetch and not blob.exists():
            subprocess.run(
                ["curl", "-q", "--proto-redir", "=https", "-fsSL", "--proto", "=https", "--retry", "3", url, "-o", blob],
                check=True,
            )
        if hashlib.new(algo, blob.read_bytes()).hexdigest() != checksum:
            raise ValueError("Unexpected digest for " + name)
        with tarfile.open(blob) as archive:
            [folder] = {m.name.split("/")[0] for m in archive.getmembers()}
            archive.extractall(scratch, filter="data")
        dest.parent.mkdir(exist_ok=True, parents=True)
        (scratch / folder).rename(dest)

    js = scratch / "validator"
    install(
        f"https://codeload.github.com/IATI/js-validator-api/tar.gz/{VALIDATOR}",
        f"validator-{VALIDATOR}.tgz",
        js,
        "191b2a46f94b0d700c521a33e944b3a90e6f393d04c9291c23074bddbb368211",
    )
    pkgs = json.loads((js / "package-lock.json").read_bytes())["packages"]
    if pkgs["node_modules/xpath"]["resolved"].split("#")[-1] != XPATH:
        raise ValueError("XPath revision mismatch")
    install(
        f"https://codeload.github.com/IATI/xpath/tar.gz/{XPATH}",
        f"xpath-{XPATH}.tgz",
        js / "node_modules/xpath",
        "9fa623d0cd28e62f9b6a071afddcce4d9ed78f0cb843b98e6558dc9a4acb683b",
    )
    for name in [
        "@xmldom/xmldom",
        "underscore",
        "date-fns",
        "@babel/runtime",
        "regenerator-runtime",
        "libxml2-wasm",
    ]:
        dep = pkgs["node_modules/" + name]
        algo, digest = dep["integrity"].split("-", 1)
        url = dep["resolved"]
        if not url.startswith("https://registry.npmjs.org/") or algo != "sha512":
            raise ValueError("Unexpected dependency " + name)
        install(
            url,
            url.split("/")[-1],
            js / "node_modules" / name,
            base64.b64decode(digest).hex(),
            algo,
        )
    return js
