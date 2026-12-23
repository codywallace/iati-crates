"""Django settings for the benchmark wrapper.

This is the project's own ``iaticloud.settings`` with exactly two values
redirected so that no data is written inside the clone:

* ``DATASET_PARENT_PATH``  - parent of ``iati-data-main/`` (XML, generated JSON)
* ``DATA_EXTRACTED_PATH``  - ``<parent>/iati-data-main/data``

Everything else (Solr URLs, Mongo connection string, FCDO_INSTANCE, the post
tool path, the shipped codelists and currency JSON files) comes from the
project's settings, which read the process environment:
``SOLR_BASE_URL``, ``MONGO_CONNECTION_STRING``, ``FCDO_INSTANCE``, ``FRESH``,
``THROTTLE_DATASET``, ``DEBUG``.
"""
import os

from iaticloud.settings import *  # noqa: F401,F403

_work = os.environ["IC_BENCH_WORK"]
DATASET_PARENT_PATH = _work
DATA_EXTRACTED_PATH = os.path.join(_work, "iati-data-main/data")
