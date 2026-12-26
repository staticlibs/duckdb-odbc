"""Prints the version of the driver: the three numbers of DuckDB and the revision of the driver, for example 2.0.1.0.

A release sets OVERRIDE_GIT_DESCRIBE or has a tag like v2.0.1.0, other builds have the revision 0. The build of the driver
and of the setup library take the version from the environment variable DUCKDB_ODBC_VERSION, see ODBC.yml and
build_windows.py. The installer reads it from the driver.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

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
    duckdb = duckdb_version()
    name = release_name()
    if not name:
        return (*duckdb, 0)
    match = re.match(r'v?(\d+)\.(\d+)\.(\d+)(?:\.(\d+))?(?![\d.])', name)
    if not match:
        sys.exit(f'ERROR: cannot get the driver version from: {name}')
    version = tuple(int(number or 0) for number in match.groups())
    if version[:3] != duckdb:
        sys.exit(f'ERROR: the release is {name}, but Cargo.lock has DuckDB {".".join(map(str, duckdb))}')
    return version


if __name__ == '__main__':
    print('.'.join(map(str, driver_version())))
