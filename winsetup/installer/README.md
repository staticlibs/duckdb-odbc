DuckDB ODBC Installer
---------------------

MSI installer for the [DuckDB ODBC driver on Windows](https://duckdb.org/docs/stable/clients/odbc/windows.html), created with the [WiX Toolset](https://en.wikipedia.org/wiki/WiX). Intended as a replacement for `odbc_install.exe`.

Besides the ODBC driver it also includes the [DuckDB Power Query Connector by MotherDuck](https://github.com/motherduckdb/duckdb-power-query-connector) and the [configuration tool](../config) (that is run as a post-install action and can be used standalone).

`duckdb_odbc_setup.dll`, the data source dialog of `odbcad32.exe`, needs the [VC redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe). The x64 driver and the configuration tool do not.

Build
-----

Necessary tools, for x64:

- Visual Studio 2026 or 2022, or their Build Tools, with the C++ workload (it includes CMake)
- Rust (stable, MSVC)
- LLVM (`libclang.dll`, for the bindings of the driver)
- Python 3, Git, and the [.NET SDK](https://dotnet.microsoft.com/download)

This script does all steps, for x64, in any command prompt:

```
python scripts\build_windows.py
```

To do them one by one, run in the "x64 Native Tools Command Prompt" of Visual Studio, in the root of the repository:

```
mkdir build\release\bin

rem driver
cargo build --release --package duckdb_odbc
copy target\release\duckdb_odbc.dll build\release\bin\

rem setup library
cmake -S winsetup -B build/winsetup -G "NMake Makefiles" -DCMAKE_BUILD_TYPE=Release -DCMAKE_RUNTIME_OUTPUT_DIRECTORY=%CD%\build\release\bin
cmake --build build/winsetup

rem configuration tool
cd winsetup\config
cargo build --release --locked
copy target\release\duckdb_odbc_config.exe ..\..\build\release\bin\
cd ..\..

rem winsetup\installer\duckdb_odbc.msi
python winsetup\installer\create_installer.py
```

The script copies these files to `dist`, downloads the Power Query connector and checks its SHA-256. WiX Toolset 5.0.2 is installed into `.wix`. Use `--arch arm64` if the files are built for ARM64.

Versions
--------

`scripts\driver_version.py` finds the version of the driver, for example `2.1.0.1`: the version of DuckDB and the revision of the driver. It uses the environment variable `DUCKDB_ODBC_VERSION`, then `OVERRIDE_GIT_DESCRIBE` or the tag of the commit, for example `v2.1.0.1`, and then `DEFAULT_VERSION` in the script. It fails if `Cargo.lock` has another DuckDB version, so change `DEFAULT_VERSION` when DuckDB is updated.

No variable has to be set. Only if the files of a release are built one by one with the commands above, set `DUCKDB_ODBC_VERSION` first: `cargo` does not look at the tag. The installer reads the version from the built files.

Windows Installer compares only three numbers, 255.255.65535 at most. The version of the package is `major.minor.(patch * 1000 + driver revision * 100 + installer revision)`:

| Driver | Installer revision | Package |
|---|---|---|
| 2.1.0.0 | 1 | 2.1.1 |
| 2.1.0.0 | 2 | 2.1.2 |
| 2.1.0.1 | 1 | 2.1.101 |
| 2.1.3.2 | 1 | 2.1.3201 |
| 2.10.0.0 | 1 | 2.10.1 |

If only the installer is changed, increase `installer_revision` in `create_installer.py`. A later version replaces an earlier one, and so does another package with the same version, for example a release after a development build. An earlier version is refused. The experimental packages (121.1.1 and 210.0.1) must be removed first, their versions are higher.

An upgrade keeps the settings of the `DuckDB` data source.

Tests
-----

The tests install the MSI with `msiexec`, and check its verbose log, the files and the registry. They use the files in `build\release\bin`, and need administrator rights:

```
python winsetup\installer\tests\test_installer.py
```

They cover installation, removal, repair, a custom directory, the Power Query connector, a connection with the installed driver, upgrades, a refused downgrade, and the rollback of a failed installation. A single test can be run with `python winsetup\installer\tests\test_installer.py InstallerTest.test_repair`.

The packages of the tests have other names, so they can be used on a machine where the DuckDB ODBC driver is installed. The logs are in `tests\logs`, the packages in `tests\packages`.

To test the real `duckdb_odbc.msi`, set `INSTALLER_TEST_REAL=1`. This is for CI: the tests refuse to start if the driver exists on the machine.
