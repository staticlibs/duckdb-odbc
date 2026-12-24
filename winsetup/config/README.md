DuckDB ODBC Configuration Utility (EXPERIMENTAL)
------------------------------------------------

[DuckDB ODBC driver on Windows](https://duckdb.org/docs/stable/clients/odbc/windows.html) can be managed using `odbcad32.exe` system utility or directly using Windows Registry editor.

Configuration settings can be set as Registry values for the particular Data Source key. This utility provides an easy way to set Data Source settings. It includes the names and descriptions of all DuckDB settings available in [duckdb_settings() table function](https://duckdb.org/docs/stable/sql/meta/duckdb_table_functions.html#duckdb_settings) and allows to set them for the specified Data Source. It also allow to add or remove DuckDB Data Sources. It is intended to be used along with [DuckDB ODBC installer](../installer).

Build
-----

Windows and Rust 1.70 or newer are necessary. The project uses the forks of two libraries, Cargo downloads the commits of them that are set in `Cargo.toml`. CI builds it with Rust 1.70, so it is not a part of the Cargo workspace of the driver:

```
cd winsetup\config
cargo test
cargo build --release
```

### DuckDB settings

The list of settings, with their default values and descriptions, is a part of the application. It comes from [resources/duckdb_settings.json](resources/duckdb_settings.json), and the **About** window shows the DuckDB version it was made from.

To use another version of DuckDB, set `DUCKDB_VERSION`. The build downloads the official command line client of this version and runs `duckdb_settings()` with it:

```
set DUCKDB_VERSION=1.4.3
cargo build --release
```

| Variable | Description |
|---|---|
| `DUCKDB_VERSION` | released version, `1.4.3` or `v1.4.3`. The build fails if it cannot be downloaded. |
| `DUCKDB_CLI` | path to a local `duckdb.exe` to use instead of the download, for example one built from source |
| `DUCKDB_SETTINGS_SAVE` | `1` to write the list to `resources/duckdb_settings.json`, so that it becomes the default |

Default values that depend on the machine, such as `threads` or `memory_limit`, are replaced with a description.

License information
-------------------

This project is released under the [Apache License 2.0](http://www.apache.org/licenses/LICENSE-2.0).

Copyright 2025, DuckDB Labs.
