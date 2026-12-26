DuckDB ODBC Installer (EXPERIMENTAL)
------------------------------------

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

The driver version comes from `OVERRIDE_GIT_DESCRIBE` or from the tag of the commit, for example `v2.0.1.0`. Other builds use the DuckDB version in `Cargo.lock`. If only the installer is changed, increase `installer_revision` in the script.

An upgrade keeps the settings of the `DuckDB` data source.

Tests
-----

The tests install the MSI with `msiexec`, and check its verbose log, the files and the registry. They use the files in `build\release\bin`, and need administrator rights:

```
python winsetup\installer\tests\test_installer.py
```

They cover installation, removal, repair, a custom directory, the Power Query connector, a connection with the installed driver, upgrades (from the first release too), a refused downgrade, and the rollback of a failed installation. A single test can be run with `python winsetup\installer\tests\test_installer.py InstallerTest.test_repair`.

The packages of the tests have other names, so they can be used on a machine where the DuckDB ODBC driver is installed. The logs are in `tests\logs`, the packages in `tests\packages`.

To test the real `duckdb_odbc.msi`, set `INSTALLER_TEST_REAL=1`. This is for CI: the tests refuse to start if the driver exists on the machine.
