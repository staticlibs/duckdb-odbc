"""Builds the driver, the setup library, the configuration tool and the MSI installer on Windows, for x64.

The files are collected in 'build/release/bin', the installer is 'winsetup/installer/duckdb_odbc.msi'.
See winsetup/installer/README.md for the tools that are necessary. It can be run in any command prompt.
"""

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

from driver_version import driver_version

REPO_DIR = Path(__file__).resolve().parent.parent
BIN_DIR = REPO_DIR / 'build' / 'release' / 'bin'
CONFIG_DIR = REPO_DIR / 'winsetup' / 'config'
INSTALLER_DIR = REPO_DIR / 'winsetup' / 'installer'


def run(command, cwd=REPO_DIR, shell=False):
    print(f'> {command if shell else subprocess.list2cmdline(command)}', flush=True)
    code = subprocess.run(command, cwd=cwd, shell=shell).returncode
    if code != 0:
        sys.exit(f'ERROR: the command failed, exit code: {code}')


def find_vcvars():
    """The environment script of the newest Visual Studio 2026 or 2022, or of their Build Tools"""
    vswhere = Path(os.environ['ProgramFiles(x86)'], 'Microsoft Visual Studio', 'Installer', 'vswhere.exe')
    if vswhere.exists():
        args = ['-products', '*', '-version', '[17.0,19.0)', '-sort', '-property', 'installationPath', '-utf8']
        output = subprocess.run([vswhere, *args], stdout=subprocess.PIPE, check=True).stdout.decode('utf-8')
        for installation in output.splitlines():
            vcvars = Path(installation, 'VC', 'Auxiliary', 'Build', 'vcvars64.bat')
            if vcvars.exists():
                return vcvars
    sys.exit('ERROR: Visual Studio 2026 or 2022 with the C++ workload is not found')


def cargo_build(project_dir, file_name, *args):
    run(['cargo', 'build', '--release', *args], cwd=project_dir)
    target_dir = Path(project_dir, os.environ.get('CARGO_TARGET_DIR', 'target'))
    shutil.copy2(target_dir / 'release' / file_name, BIN_DIR)


def build_setup(vcvars):
    build_dir = REPO_DIR / 'build' / 'winsetup'
    configure = ['cmake', '-S', 'winsetup', '-B', str(build_dir), '-G', 'NMake Makefiles']
    configure += ['-DCMAKE_BUILD_TYPE=Release', f'-DCMAKE_RUNTIME_OUTPUT_DIRECTORY={BIN_DIR}']
    commands = [['call', str(vcvars)], configure, ['cmake', '--build', str(build_dir)]]
    # in one shell, the environment script changes only its own
    run(' && '.join(subprocess.list2cmdline(c) for c in commands), shell=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.parse_args()

    if sys.platform != 'win32':
        sys.exit('ERROR: this script only works on Windows')
    # checked first, because the build of the driver takes long
    for tool in ('cargo', 'dotnet'):
        if shutil.which(tool) is None:
            sys.exit(f'ERROR: {tool} is not found, see winsetup/installer/README.md')
    vcvars = find_vcvars()
    # for the driver and the setup library
    os.environ['DUCKDB_ODBC_VERSION'] = '.'.join(map(str, driver_version()))
    print(f"Driver version: {os.environ['DUCKDB_ODBC_VERSION']}", flush=True)
    BIN_DIR.mkdir(parents=True, exist_ok=True)

    print('=== Setup library', flush=True)
    build_setup(vcvars)
    print('=== Driver', flush=True)
    cargo_build(REPO_DIR, 'duckdb_odbc.dll', '--package', 'duckdb_odbc')
    print('=== Configuration tool', flush=True)
    cargo_build(CONFIG_DIR, 'duckdb_odbc_config.exe', '--locked')
    print('=== Installer', flush=True)
    run([sys.executable, str(INSTALLER_DIR / 'create_installer.py')])


if __name__ == '__main__':
    main()
