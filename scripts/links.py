"""Check repository Markdown links and heading anchors offline, including packaged docs."""

import re
import subprocess
from pathlib import Path
from urllib.parse import unquote, urlsplit

from workspace import COMMUNITY, LEGAL, REPO, ROOT


def targets(text):
    # This repository uses inline Markdown links, ATX headings and fenced examples.
    prose = re.sub(r"^```.*?^```[ \t]*$", "", text, flags=re.MULTILINE | re.DOTALL)
    yield from re.findall(r"\]\(([^)\s]+)\)", prose)


def headings(text):
    for title in re.findall(r"^#{1,6} (.*)$", text, re.MULTILINE):
        yield re.sub(r"[^\w -]", "", title.lower()).replace(" ", "-")


def resolve(page, url):
    parts = urlsplit(url)
    if (
        page.match("crates/*/README.md")
        and not parts.scheme
        and (parts.path or parts.netloc)
    ):
        raise ValueError(f"{page.name}: use an absolute link in a packaged README")
    if parts.scheme or parts.netloc:
        if parts.scheme != "https" or not parts.hostname or parts.username or parts.password:
            raise ValueError(f"{page.name}: invalid external link")
        if url.startswith((REPO + "/blob/main/", REPO + "/tree/main/")):
            target = ROOT / unquote(parts.path.split("/main/", 1)[1])
            # main can serve different terms from the branch or package being read.
            rel = target.resolve().relative_to(ROOT)
            if rel == Path("LICENSE") or rel.is_relative_to(LEGAL) or rel.as_posix() in COMMUNITY:
                raise ValueError(f"{page.name}: avoid default-branch policy links: {url}")
        elif url.startswith(REPO + "#"):
            target = ROOT
        else:
            return None
    else:
        target = page.parent / unquote(parts.path) if parts.path else page
    path = target.resolve()
    if (
        not path.is_relative_to(ROOT)
        or not path.exists()
        or any(
            p.startswith(".env") or p in {"local-docs", ".git", "target"}
            for p in path.relative_to(ROOT).parts
        )
    ):
        raise ValueError(f"{page.relative_to(ROOT)}: invalid source link {url}")
    if parts.fragment:
        source = path / "README.md" if path.is_dir() else path
        if source.suffix != ".md" or unquote(parts.fragment) not in headings(source.read_text()):
            raise ValueError(f"{page.relative_to(ROOT)}: missing heading for {url}")
    return path


def pages():
    files = subprocess.check_output(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "*.md"],
        cwd=ROOT,
        text=True,
    )
    for name in files.split("\0"):
        if name and not name.startswith("local-docs/") and (ROOT / name).is_file():
            yield ROOT / name


if __name__ == "__main__":
    count = 0
    docs = list(pages())
    for page in docs:
        for url in targets(page.read_text()):
            if resolve(page, url) is not None:
                count += 1
    # Issue forms render links from YAML, outside the Markdown file inventory.
    for form in sorted((ROOT / ".github/ISSUE_TEMPLATE").glob("*.yml")):
        for url in re.findall(re.escape(REPO) + r"/(?:blob|tree)/main/[^\s)\]>\"']+", form.read_text()):
            resolve(form, url)
            count += 1
    print(f"Checked {count} source links in {len(docs)} Markdown files and issue forms")
