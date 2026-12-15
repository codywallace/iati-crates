# SPDX-License-Identifier: AGPL-3.0-only
"""Review IATI source changes. Python 3.11+. No third-party dependencies.

Read Git metadata only. Never check out or execute an upstream tree.
Publish writes a single review manifest on a dedicated branch using GitHub REST.
"""

import base64
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import time
import subprocess
import tempfile
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import HTTPRedirectHandler, Request, build_opener
import zlib

PROJECT = "codywallace/iati-crates"
OWNER = "codywallace"
PROJECT_ID = 1069485870
OWNER_ID = 115330226
BOT_ID = 41898282
ROOT = Path(__file__).resolve().parents[1]
BOT = "github-actions[bot]"
BASE = "main"
WATCH = "standards/upstream-watch.json"
MARKER = "<!-- iati-upstream-v1 -->"
REVERTED = "<!-- iati-upstream-reverted -->"
MESSAGE = "chore: review IATI upstream inputs"
VERSIONED = ("IATI-Schemas", "IATI-Codelists", "IATI-Rulesets", "IATI-Validator-Codelists")
VERSIONS = ("version-2.01", "version-2.02", "version-2.03")
FIXED = {
    "IATI-Codelists-NonEmbedded": "master",
    "validator-rule-tracker": "main",
    "js-validator-api": "develop",
    "xpath": "master",
    "validator-web": "develop",
    "validator-services": "develop",
    "apim-iati-gateway": "develop",
    "datastore-solr-configs": "develop",
    "bulk-data-service": "develop",
    "datastore-services": "develop",
}
LIMIT = 2_000_000


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def oid(value):
    require(isinstance(value, str) and re.fullmatch("[0-9a-f]{40}", value), "Invalid Git ID")
    return value


def encode(value):
    return (json.dumps(value, sort_keys=True, indent=2, ensure_ascii=True) + "\n").encode()


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def pairs(entries):
    result = dict(entries)
    require(len(result) == len(entries), "Duplicate object key")
    return result


def read_json(data):
    return json.loads(data, object_pairs_hook=pairs)


def generated(branch):
    return bool(
        isinstance(branch, str) and re.fullmatch(r"automation/iati-upstream-[a-f0-9]{16}", branch)
    )


def check_write(path, method, body):
    """Only the exact operations used by publish(). A token scope is broader."""
    require(isinstance(body, dict), "Missing body")
    if path == "git/trees":
        require(set(body) == {"base_tree", "tree"} and len(body["tree"]) == 1, "Unexpected tree")
        oid(body["base_tree"])
        item = body["tree"][0]
        require(
            set(item) == {"path", "mode", "type", "content"}
            and item["path"] == WATCH
            and item["mode"] == "100644"
            and item["type"] == "blob",
            "Unexpected path",
        )
        raw = item["content"].encode()
        require(len(raw) <= 800_000 and encode(validate(read_json(raw))) == raw, "Unexpected inventory")
    elif path == "git/commits":
        require(
            set(body) == {"parents", "tree", "message"}
            and len(body["parents"]) in {1, 2}
            and re.fullmatch(MESSAGE + r"\n\n[0-9a-f]{64}", body["message"]),
            "Unexpected commit",
        )
        for sha in [body["tree"], *body["parents"]]:
            oid(sha)
    elif path.startswith("git/refs"):
        require(set(body) == ({"sha", "ref"} if method == "POST" else {"sha", "force"}), "Ref fields")
        oid(body["sha"])
    elif path == "pulls":
        require(
            set(body) == {"title", "base", "head", "draft", "body"}
            and body["base"] == BASE
            and generated(body["head"])
            and body["draft"] is False
            and body["body"].startswith(MARKER),
            "Unexpected PR",
        )
    elif path.endswith("/requested_reviewers"):
        require(body == {"reviewers": [OWNER]}, "Unexpected reviewer")
    else:
        require(
            set(body) in ({"body"}, {"body", "state"})
            and body.get("state", "closed") == "closed"
            and body["body"].startswith(MARKER),
            "Unexpected PR edit",
        )


def api(path, method="GET", body=None, *, missing=False):
    require(
        path.startswith("/repos/")
        and all(part not in {".", "..", ""} for part in path.split("?", 1)[0].split("/")[1:]),
        "Unexpected endpoint",
    )
    headers = {"Accept": "application/vnd.github+json", "User-Agent": "iati-upstream-review"}
    token = os.getenv("GH_TOKEN")
    if token:
        headers["Authorization"] = "Bearer " + token
    if method != "GET":
        prefix = "/repos/" + PROJECT + "/"
        allowed = {
            "POST": r"(?:git/(?:trees|commits|refs)|pulls|pulls/[0-9]+/requested_reviewers)",
            "PATCH": r"(?:git/refs/heads/automation/iati-upstream-[a-f0-9]{16}|pulls/[0-9]+)",
        }
        require(
            token
            and path.startswith(prefix)
            and method in allowed
            and re.fullmatch(allowed[method], path[len(prefix) :]),
            "Write scope denied",
        )
        check_write(path[len(prefix) :], method, body)
        if path.endswith("/git/refs"):
            require(
                re.fullmatch("refs/heads/automation/iati-upstream-[a-f0-9]{16}", body["ref"]),
                "Unexpected ref",
            )
        if method == "PATCH" and "/git/refs/" in path:
            require(body.get("force") is False, "Refusing forced push")
        headers["Content-Type"] = "application/json"
    req = Request(
        "https://api.github.com" + path,
        headers=headers,
        method=method,
        data=encode(body) if body is not None else None,
    )
    for attempt in range(3):
        try:
            with build_opener(NoRedirect).open(req, timeout=25) as response:
                payload = response.read(12_000_001)
            require(len(payload) <= 12_000_000, "API response too large")
            return read_json(payload)
        except HTTPError as exc:
            if missing and exc.code == 404:
                return None
            if method != "GET" or exc.code not in {429, 500, 502, 503, 504} or attempt == 2:
                raise ValueError(f"GitHub {method} {path} returned HTTP {exc.code}") from None
        except (URLError, TimeoutError):
            if method != "GET" or attempt == 2:
                raise ValueError(f"Network failure on {method} {path}") from None
        time.sleep(2**attempt)


def pages(path):
    sep = "&" if "?" in path else "?"
    for page in range(1, 21):
        rows = api(f"{path}{sep}per_page=100&page={page}")
        require(isinstance(rows, list), "Non-list GitHub page")
        yield from rows
        if len(rows) < 100:
            return
    raise ValueError("Pagination exceeded guard. Refusing a partial result.")


def input_pins():
    """Cross-check the watch set with every active standards and service input."""
    pins = {}
    for key, item in read_json((ROOT / "standards/sources.json").read_bytes()).items():
        repo = item["repository"].split("/")[-1]
        require(repo in VERSIONED or repo in FIXED, "Review additional standard")
        branch = "version-" + key.split("-")[-1] if repo in VERSIONED else FIXED[repo]
        pins[repo + "@" + branch] = (item["commit"], set(item["sha256"]))
    services = read_json((ROOT / "standards/validator-sources.json").read_bytes())
    for repo, revision in services["repositories"].items():
        pins[repo + "@" + FIXED[repo]] = (
            revision,
            {p.split("/", 1)[1] for p in services["files"] if p.startswith(repo + "/")},
        )
    pins["xpath@master"] = ("a1997c9b2cf45357c6372a49499007880cb19acb", {"package.json"})
    return pins


PINS = input_pins()


def wanted(repo, name):
    p = name.lower()
    if repo in FIXED and name in PINS.get(repo + "@" + FIXED[repo], (None, set()))[1]:
        return True
    if repo == "xpath":
        return p.endswith((".js", ".ts", "package.json"))
    if repo == "validator-services":
        return p.endswith((".js", ".ts", ".json", ".sql")) and not p.startswith(("test/", ".github/"))
    if repo in {
        "validator-web",
        "apim-iati-gateway",
        "datastore-solr-configs",
        "bulk-data-service",
        "datastore-services",
    }:
        return False
    if repo == "IATI-Schemas":
        return p.endswith(".xsd")
    if repo in {"IATI-Codelists", "IATI-Codelists-NonEmbedded"}:
        return p.endswith((".xsd", ".xml"))
    if repo == "IATI-Rulesets":
        return (p.startswith("rulesets/") and p.endswith(".json")) or p in {
            "schema.json",
            "schema_py.json",
        }
    if repo == "IATI-Validator-Codelists":
        return p.endswith((".xml", ".json")) or p in {
            "iati-codelists",
            "gen.sh",
            "mappings_to_codelist_rules.py",
        }
    if repo == "validator-rule-tracker":
        return p.endswith((".csv", ".js", ".ts", ".json")) or p == ".github/workflows/buildcsv.yml"
    if repo == "js-validator-api":
        if p.endswith((".md", ".rst")):
            return False
        return p.startswith(("services/", "advisory-definitions/", "schemas/", "config/")) or (
            p.endswith((".js", ".cjs", ".mjs", ".ts", ".json", ".xsd"))
            and not p.startswith(
                (
                    ".github/",
                    "integration-tests/",
                    "security-tests/",
                    "local-dev/",
                    "postman/",
                    "test/",
                    "tests/",
                )
            )
            and "-unit-tests/" not in p
        )
    raise ValueError("Unknown upstream repository")


def valid_ref(repo, branch):
    if repo in VERSIONED:
        return (
            branch in VERSIONS
            or bool(re.fullmatch(r"version-[0-9]{1,2}\.[0-9]{2}", branch))
            and tuple(map(int, branch[8:].split("."))) > (2, 3)
        )
    return repo in FIXED and (
        branch == FIXED[repo] or (repo == "js-validator-api" and branch in {"main", "master"})
    )


def check_path(repo, path):
    require(
        isinstance(path, str)
        and 0 < len(path) <= 500
        and all(part not in ("", ".", "..") for part in path.split("/"))
        and "\\" not in path
        and path.isprintable()
        and wanted(repo, path),
        "Bad watch path",
    )


def validate(state):
    require(
        isinstance(state, dict)
        and set(state) == {"format", "sources"}
        and type(state["format"]) is int
        and state["format"] == 1,
        "Unsupported watch format",
    )
    sources = state["sources"]
    required = {r + "@" + v for r in VERSIONED for v in VERSIONS}
    required.update(r + "@" + b for r, b in FIXED.items())
    require(isinstance(sources, dict) and required <= sources.keys(), "Missing required source")
    for label, entry in sources.items():
        repo, branch = label.split("@")
        require(valid_ref(repo, branch), "Unexpected source or branch")
        require(
            set(entry) == {"commit", "files"} and isinstance(entry["files"], dict) and entry["files"],
            "Empty or malformed source",
        )
        oid(entry["commit"])
        for path, sha in entry["files"].items():
            check_path(repo, path)
            oid(sha)
    require(len(encode(state)) <= 800_000, "Manifest too large")
    return state


def git_preview():
    """Anonymous local preview. No persistent refs, hooks, user config or checkout."""
    sources = {}
    with tempfile.TemporaryDirectory() as folder:
        env = {
            "HOME": folder,
            "PATH": os.defpath + os.pathsep + "/opt/homebrew/bin",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_TERMINAL_PROMPT": "0",
            "GIT_ALLOW_PROTOCOL": "https",
            "GIT_NO_LAZY_FETCH": "1",
        }

        def git(*args):
            return subprocess.check_output(
                [
                    "git",
                    "-c",
                    "credential.helper=",
                    "-c",
                    "http.followRedirects=false",
                    "-c",
                    "gc.auto=0",
                    "-c",
                    "core.hooksPath=" + os.devnull,
                    *args,
                ],
                cwd=folder,
                env=env,
                timeout=120,
            )

        git("init", "--quiet", "--bare", "--template=")
        for repo in (*VERSIONED, *FIXED):
            url = "https://github.com/IATI/" + repo + ".git"
            heads = {}
            for line in git("ls-remote", "--heads", url).decode().splitlines():
                sha, ref = line.split("\t")
                branch = ref.removeprefix("refs/heads/")
                if valid_ref(repo, branch):
                    require(branch not in heads, "Duplicate Git branch")
                    heads[branch] = oid(sha)
            required = set(VERSIONS) if repo in VERSIONED else {FIXED[repo]}
            require(required <= heads.keys(), f"Missing branch for {repo}")
            git(
                "fetch",
                "--quiet",
                "--no-write-fetch-head",
                "--no-tags",
                "--no-recurse-submodules",
                "--depth=1",
                "--filter=blob:none",
                url,
                *sorted(set(heads.values())),
            )
            for branch, sha in sorted(heads.items()):
                files = {}
                for entry in git("ls-tree", "-rz", sha).split(b"\0")[:-1]:
                    header, path = entry.decode().split("\t", 1)
                    mode, kind, blob = header.split()
                    if wanted(repo, path):
                        require(
                            kind in {"blob", "commit"} and mode != "120000" and path not in files,
                            "Unsupported Git tree entry",
                        )
                        files[path] = oid(blob)
                sources[repo + "@" + branch] = dict(commit=sha, files=files)
    return validate({"format": 1, "sources": sources})


def collect():
    sources = {}
    for repo in (*VERSIONED, *FIXED):
        prefix = "/repos/IATI/" + repo
        heads = {}
        for branch in pages(prefix + "/branches"):
            name = branch["name"]
            if valid_ref(repo, name):
                require(name not in heads, "Duplicate branch in pagination")
                heads[name] = oid(branch["commit"]["sha"])
        needed = set(VERSIONS) if repo in VERSIONED else {FIXED[repo]}
        require(needed <= heads.keys(), f"Expected branch missing from {repo}")
        for name, revision in sorted(heads.items()):
            commit = api(prefix + "/git/commits/" + revision)
            require(commit["sha"] == revision, "Commit identity mismatch")
            tree_id = oid(commit["tree"]["sha"])
            tree = api(prefix + f"/git/trees/{tree_id}?recursive=1")
            require(
                tree["sha"] == tree_id and tree["truncated"] is False, f"Partial or wrong tree for {repo}"
            )
            files = {}
            for item in tree["tree"]:
                path = item["path"]
                if item["type"] == "tree" or not wanted(repo, path):
                    continue
                check_path(repo, path)
                require(
                    item["type"] in {"blob", "commit"}
                    and item.get("mode") != "120000"
                    and path not in files,
                    "Unsupported or duplicate tree entry",
                )
                files[path] = oid(item["sha"])
            require(files, f"No watched files on {repo}/{name}")
            sources[repo + "@" + name] = {"commit": revision, "files": files}
    return validate({"format": 1, "sources": sources})


def reviewed():
    path = ROOT / WATCH
    require(not path.is_symlink() and not path.parent.is_symlink(), "No symlinked baseline")
    if not path.exists():
        return {"format": 1, "sources": {}}
    require(path.is_file() and path.stat().st_size <= 800_000, "Unexpected baseline")
    raw = path.read_bytes()
    result = validate(read_json(raw))
    require(encode(result) == raw, "Noncanonical baseline")
    return result


def reconcile(base, observed, pending=None):
    """Retain a previous revision if only unrelated files changed."""
    chosen = {}
    for label, new in observed["sources"].items():
        for prior in (base, pending):
            old = prior["sources"].get(label) if prior else None
            if old and old["files"] == new["files"]:
                new = old
                break
        chosen[label] = new
    return validate({"format": 1, "sources": chosen})


def changes(base, after):
    left, right = base["sources"], after["sources"]
    result = []
    for key in sorted(left.keys() | right.keys()):
        a = left.get(key, {}).get("files", {})
        b = right.get(key, {}).get("files", {})
        if a != b:
            result.append(
                (
                    key,
                    len(b.keys() - a.keys()),
                    sum(a[p] != b[p] for p in a.keys() & b.keys()),
                    len(a.keys() - b.keys()),
                )
            )
    return result


def report(base, after):
    rows = changes(base, after)
    lines = [MARKER, "", "## IATI upstream review", ""]
    if not base["sources"]:
        lines += [
            "**Initial inventory.** Check this against the existing project pins before acceptance.",
            "",
        ]
    lines += ["| Source | Added | Changed | Removed | Evidence |", "| --- | ---: | ---: | ---: | --- |"]
    for key, added, edited, removed in rows:
        repo, branch = key.split("@")
        old = base["sources"].get(key, {}).get("commit")
        new = after["sources"].get(key, {}).get("commit")
        target = f"compare/{old}...{new}" if old and new else "tree/" + (new or old)
        url = f"https://github.com/IATI/{repo}/{target}"
        lines.append(f"| {repo} · {branch} | {added} | {edited} | {removed} | [Inspect]({url}) |")
    lines += [
        "",
        "Only the review inventory changes. The package inputs and historic reports stay pinned.",
        "The manifest records exact watched paths and Git object IDs. A comparison link may also show unrelated changes.",
        "",
        "- Compare changed definitions, severities, applicability and source terms.",
        "- Run the relevant generators and regressions in a separate reviewed change if adoption is needed.",
        "- Review CI, contributor rights and the exact head before accepting the inventory.",
        "",
        "",
    ]
    lines += [
        "### Active lock comparison",
        "",
        "| Source | Pin | Observed | Missing pinned paths |",
        "| --- | --- | --- | ---: |",
    ]
    for label, (pin, required) in sorted(PINS.items()):
        entry = after["sources"][label]
        missing = required - entry["files"].keys()
        lines.append(f"| {label} | `{pin}` | `{entry['commit']}` | {len(missing)} |")
        if missing:
            lines.append("| Missing | " + ", ".join("`" + p + "`" for p in sorted(missing)) + " | | |")
    lines.append(f"\nInventory SHA-256 `{digest(encode(after))}`")
    return "\n".join(lines)


def pack(state):
    text = base64.b64encode(zlib.compress(encode(validate(state)), 9)).decode()
    require(len(text) < 110_000, "Snapshot exceeds the job output limit")
    return text


def unpack(text):
    require(0 < len(text) < 110_000, "Missing or oversized snapshot")
    decoder = zlib.decompressobj()
    data = decoder.decompress(base64.b64decode(text, validate=True), LIMIT)
    require(decoder.eof and not decoder.unused_data, "Incomplete or excessive snapshot")
    result = validate(read_json(data))
    require(encode(result) == data, "Noncanonical transferred inventory")
    return result


def local(path, *args, **kwargs):
    return api(f"/repos/{PROJECT}/{path}", *args, **kwargs)


def head(name):
    ref = local("git/ref/heads/" + name, missing=True)
    if ref is None:
        return None
    require(ref["ref"] == "refs/heads/" + name, "Unexpected branch")
    return oid(ref["object"]["sha"])


def bot(user):
    return (user or {}).get("login") == BOT and user.get("id") == BOT_ID and user.get("type") == "Bot"


def existing(tip, base_sha):
    """Inspect only trusted metadata. Refuse branch takeover or unrelated work."""
    commit = local("commits/" + tip)
    require(
        commit["sha"] == tip
        and bot(commit.get("author"))
        and bot(commit.get("committer"))
        and commit["commit"]["verification"]["verified"] is True
        and commit["commit"]["message"].startswith(MESSAGE + "\n"),
        "Unexpected branch author",
    )
    diff = local(f"compare/{base_sha}...{tip}")
    require(
        [f["filename"] for f in diff["files"]] == [WATCH]
        and diff["files"][0]["status"] in {"added", "modified"},
        "Review branch has other changes",
    )
    data = local(f"contents/{WATCH}?ref={tip}")
    require(data["type"] == "file" and data["encoding"] == "base64", "Not a watch manifest")
    raw = base64.b64decode(data["content"])
    require(len(raw) <= LIMIT, "Existing manifest too large")
    state = validate(read_json(raw))
    require(
        raw == encode(state) and commit["commit"]["message"] == MESSAGE + "\n\n" + digest(raw),
        "Unrecognized generated commit",
    )
    parents = commit["parents"]
    require(len(parents) in {1, 2}, "Unexpected branch parents")
    return state, oid(parents[-1]["sha"])


def write_branch(branch, sha, prior, state):
    require(head(BASE) == sha and head(branch) == prior, "Ref changed during scan")
    parent = local("git/commits/" + sha)
    require(parent["sha"] == sha, "Wrong base commit")
    tree = local(
        "git/trees",
        "POST",
        {
            "base_tree": oid(parent["tree"]["sha"]),
            "tree": [
                {"path": WATCH, "mode": "100644", "type": "blob", "content": encode(state).decode()}
            ],
        },
    )
    parents = [sha] if prior is None else [prior, sha]
    commit = local(
        "git/commits",
        "POST",
        {
            "tree": oid(tree["sha"]),
            "parents": parents,
            "message": MESSAGE + "\n\n" + digest(encode(state)),
        },
    )
    tip = oid(commit["sha"])
    require(head(BASE) == sha and head(branch) == prior, "Concurrent branch update")
    if prior is None:
        local("git/refs", "POST", {"ref": "refs/heads/" + branch, "sha": tip})
    else:
        local("git/refs/heads/" + branch, "PATCH", {"force": False, "sha": tip})
    require(head(branch) == tip, "Review branch moved")
    return tip


def request_review(number, tip, changed):
    status = local(f"pulls/{number}/requested_reviewers")
    if any(u["login"] == OWNER and u["id"] == OWNER_ID for u in status["users"]):
        return
    if not changed:
        for r in pages(f"/repos/{PROJECT}/pulls/{number}/reviews"):
            if (
                (r.get("user") or {}).get("login") == OWNER
                and r["user"]["id"] == OWNER_ID
                and r.get("commit_id") == tip
                and r.get("state") in {"APPROVED", "CHANGES_REQUESTED"}
            ):
                return
    local(f"pulls/{number}/requested_reviewers", "POST", {"reviewers": [OWNER]})


def own_pr(pr, branch):
    return (
        pr["head"]["repo"]["full_name"] == PROJECT
        and pr["head"]["repo"]["id"] == PROJECT_ID
        and pr["head"]["ref"] == branch
        and pr["base"]["ref"] == BASE
        and pr["base"]["repo"]["id"] == PROJECT_ID
        and bot(pr.get("user"))
        and type(pr["number"]) is int
        and pr["number"] > 0
        and (pr.get("body") or "").startswith(MARKER)
    )


def publish(base, observed, sha):
    oid(sha)
    validate(observed)
    require(head(BASE) == sha, "Default branch moved. Run again.")
    # A fresh base inventory uses a fresh namespace after a squash merge.
    branch = "automation/iati-upstream-" + digest(encode(base))[:16]
    query = urlencode(
        {
            "head": OWNER + ":" + branch,
            "base": BASE,
            "state": "all",
            "sort": "created",
            "direction": "desc",
        }
    )
    prs = list(pages(f"/repos/{PROJECT}/pulls?" + query))
    for pr in prs:
        require(own_pr(pr, branch), "Unrecognized PR identity")
    opened = [pr for pr in prs if pr["state"] == "open"]
    require(len(opened) <= 1, "Multiple open review PRs")
    pr = opened[0] if opened else None
    if not pr and not changes(base, observed):
        return "Unchanged"
    prior = head(branch)
    if pr:
        require(prior and pr["head"]["sha"] == prior, "PR head moved")
    pending, based_on = existing(prior, sha) if prior else (None, None)
    after = reconcile(base, observed, pending)
    body = report(base, after)
    if not changes(base, after):
        # This can only be an open, previously identified bot PR.
        require(pr and head(branch) == prior and head(BASE) == sha, "Stale PR state")
        local(
            f"pulls/{pr['number']}",
            "PATCH",
            {
                "state": "closed",
                "body": pr["body"].rstrip()
                + "\n\nThe watched files reverted to the reviewed baseline.\n"
                + REVERTED,
            },
        )
        return "Closed obsolete bot PR after an upstream reversion"
    if not pr and prs and all(p["state"] == "closed" for p in prs):
        # Respect a maintainer closing the proposal, even if the branch was deleted.
        if prs[0]["body"].strip().endswith(digest(encode(after)) + chr(96)):
            return "Identical proposal previously closed"
    changed = pending != after or based_on != sha
    tip = write_branch(branch, sha, prior, after) if changed else prior
    if changed:
        require(existing(tip, sha) == (after, sha), "Generated commit could not be verified")
    require(head(BASE) == sha and head(branch) == tip, "Refs changed before PR operation")
    if not pr:
        pr = local(
            "pulls",
            "POST",
            {
                "title": "Review IATI upstream inputs",
                "base": BASE,
                "head": branch,
                "body": body,
                "draft": False,
            },
        )
        result = "Opened"
        changed = True
    elif pr["body"] != body:
        local(f"pulls/{pr['number']}", "PATCH", {"body": body})
        result = "Refreshed"
    else:
        result = "Updated base" if changed else "Already pending"
    number = int(pr["number"])
    current = local(f"pulls/{number}")
    require(
        current["head"]["sha"] == tip
        and current["state"] == "open"
        and own_pr(current, branch)
        and head(BASE) == sha
        and head(branch) == tip,
        "Unexpected PR revision",
    )
    request_review(number, tip, changed)
    return f"{result} https://github.com/{PROJECT}/pull/{number}"


def main():
    require(sys.argv[1:] in (["inspect"], ["scan"], ["publish"]), "Use inspect, scan or publish")
    mode = sys.argv[1]
    base = reviewed()
    if mode == "publish":
        env = os.environ
        require(
            env.get("IATI_UPSTREAM_PROPOSALS") == "1"
            and env["GITHUB_REPOSITORY"] == PROJECT
            and env["GITHUB_REF"] == "refs/heads/main"
            and env["GITHUB_EVENT_NAME"] in {"schedule", "workflow_dispatch"}
            and env["GITHUB_ACTIONS"] == "true"
            and env["GH_TOKEN"]
            and env["GITHUB_REPOSITORY_ID"] == str(PROJECT_ID)
            and env["GITHUB_ACTOR_ID"] == str(OWNER_ID)
            and env["GITHUB_TRIGGERING_ACTOR"] == OWNER
            and env["GITHUB_WORKFLOW_REF"]
            == PROJECT + "/.github/workflows/iati-upstream.yml@refs/heads/main"
            and env["GITHUB_WORKFLOW_SHA"] == env["GITHUB_SHA"]
            and env["IATI_ALLOW_PR"] == "true",
            "Publishing outside the approved workflow",
        )
        sha = oid(env["GITHUB_SHA"])
        candidate = unpack(env["IATI_CANDIDATE"])
        print(publish(base, candidate, sha))
        return
    observed = git_preview() if mode == "inspect" else collect()
    msg = report(base, reconcile(base, observed)) if changes(base, observed) else "No watched changes."
    print(msg)
    if mode == "scan":
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
            print(msg, file=out)
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="ascii") as out:
            print("candidate=" + pack(observed), file=out)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError, zlib.error, subprocess.SubprocessError) as exc:
        sys.exit(f"Upstream review failed: {exc}")
