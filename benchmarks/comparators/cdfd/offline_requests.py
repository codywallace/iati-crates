"""Serve the CDFD tools' reference-data HTTP GETs from a local, pinned mirror.

The flattener (iatiflattener), its XLSX grouper and the backend's codelist importer all call
``requests.get(<url>)`` for codelists / exchange rates / country->currency map at run time.
``install(refdata_dir)`` replaces ``requests.get`` with a function that maps

    https://<host>/<path>  ->  <refdata_dir>/<host>/<path>

(the layout written by ``fetch_refdata.sh``) and raises for anything that is not mirrored, so a
benchmark run is (a) pinned to known bytes and (b) provably makes no network calls.
Nothing in the cloned repositories is modified.
"""
import csv
import json
import os

_LOG = []          # (url, path, bytes) for every served request
_STATUS = {}       # url -> http status recorded in MANIFEST.tsv


class MirrorMiss(RuntimeError):
    pass


class _FakeResponse(object):
    def __init__(self, url, status_code, path=None):
        self.url = url
        self.status_code = status_code
        self._path = path
        self.headers = {}
        self.ok = status_code < 400

    @property
    def content(self):
        if self._path is None:
            return b""
        with open(self._path, "rb") as fh:
            return fh.read()

    @property
    def text(self):
        return self.content.decode("utf-8")

    def json(self, **kwargs):
        with open(self._path, "rb") as fh:
            return json.loads(fh.read().decode("utf-8"), **kwargs)

    def iter_content(self, chunk_size=1, decode_unicode=False):
        # iatiflattener downloads rates with iter_content(chunk_size=128); keep that I/O pattern.
        with open(self._path, "rb") as fh:
            while True:
                chunk = fh.read(chunk_size or 8192)
                if not chunk:
                    break
                yield chunk

    def raise_for_status(self):
        if self.status_code >= 400:
            raise RuntimeError("HTTP %s for %s (offline mirror)" % (self.status_code, self.url))


def install(refdata_dir):
    """Monkeypatch ``requests.get``; returns the request log list."""
    import requests

    refdata_dir = os.path.abspath(refdata_dir)
    manifest = os.path.join(refdata_dir, "MANIFEST.tsv")
    if os.path.isfile(manifest):
        with open(manifest, newline="") as fh:
            for row in csv.DictReader(fh, delimiter="\t"):
                _STATUS[row["url"]] = int(row["http_status"])

    def fake_get(url, *args, **kwargs):
        rel = url.split("://", 1)[1]
        path = os.path.join(refdata_dir, rel)
        if os.path.isfile(path):
            _LOG.append((url, path, os.path.getsize(path)))
            return _FakeResponse(url, 200, path)
        status = _STATUS.get(url)
        if status is not None and status != 200:
            _LOG.append((url, None, 0))
            return _FakeResponse(url, status, None)
        raise MirrorMiss("offline mode: %s is not in the refdata mirror %s" % (url, refdata_dir))

    def refuse(*args, **kwargs):
        raise MirrorMiss("offline mode: unexpected network call %r %r" % (args, kwargs))

    requests.get = fake_get
    # Belt and braces: anything that bypasses requests.get (Session, post, ...) fails loudly.
    requests.post = refuse
    requests.Session.request = refuse
    return _LOG


def request_log():
    return list(_LOG)
