"""Prints the version of the driver: the three numbers of DuckDB and the revision of the driver, for example 2.0.1.0.

It is the first of these that exists:
- the environment variable DUCKDB_ODBC_VERSION
- the release: OVERRIDE_GIT_DESCRIBE or the tag of the commit, for example v2.0.1.0
- DEFAULT_VERSION

CI and build_windows.py pass it to the builds of the driver and of the setup library in DUCKDB_ODBC_VERSION. The installer
reads it from the built files.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

# has to be changed together with the version of DuckDB in Cargo.lock
DEFAULT_VERSION = '2.1.0.0'

REPO_DIR = Path(__file__).resolve().parent.parent


def duckdb_version():
    """It is encoded in the version of libduckdb-sys: 1.20100.0 has DuckDB 2.1.0"""
    lock = (REPO_DIR / 'Cargo.lock').read_text(encoding='utf-8')
    match = re.search(r'name = "libduckdb-sys"\nversion = "\d+\.(\d+)\.', lock)
    if not match:
        sys.exit('ERROR: cannot find the version of libduckdb-sys in Cargo.lock')
    number = int(match.group(1))
    return number // 10000, number // 100 % 100, number % 100


def release_name():
    override = os.environ.get('OVERRIDE_GIT_DESCRIBE', '').strip()
    if override:
        return override
    command = ['git', 'describe', '--tags', '--exact-match', '--match', 'v*.*.*.*']
    try:
        result = subprocess.run(command, cwd=REPO_DIR, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except FileNotFoundError:
        return ''
    return result.stdout.decode('utf-8').strip() if result.returncode == 0 else ''


def driver_version():
    given = os.environ.get('DUCKDB_ODBC_VERSION', '').strip()
    if given:
        source, pattern = 'DUCKDB_ODBC_VERSION', r'(\d+)\.(\d+)\.(\d+)\.(\d+)$'
    else:
        given, source, pattern = release_name(), 'the release', r'v?(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?(?![\d.])'
        if not given:
            given, source = DEFAULT_VERSION, 'DEFAULT_VERSION in scripts/driver_version.py'
    match = re.match(pattern, given)
    if not match:
        sys.exit(f'ERROR: {source} is not a version of the driver: {given}')
    version = tuple(int(number or 0) for number in match.groups())
    duckdb = duckdb_version()
    if version[:3] != duckdb:
        sys.exit(f'ERROR: {source} is {given}, but Cargo.lock has DuckDB {".".join(map(str, duckdb))}')
    return '.'.join(map(str, version))


if __name__ == '__main__':
    print(driver_version())
