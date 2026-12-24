/*
 * Copyright 2025, DuckDB Labs
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 * http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use std::env;
use std::fs;
use std::path::Path;

#[path = "build/duckdb_settings.rs"]
mod duckdb_settings;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build");
    println!("cargo:rerun-if-changed=resources");

    let settings = duckdb_settings::load().unwrap_or_else(|e| {
        eprintln!("Cannot get the list of DuckDB settings: {}", e);
        std::process::exit(1);
    });
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR is not set");
    fs::write(Path::new(&out_dir).join("duckdb_settings.rs"), settings.to_rust())
        .expect("Cannot write the list of DuckDB settings");

    let resources = Path::new(&out_dir).join("duckdb_odbc_config.rc");
    let manifest = fs::read_to_string("resources/duckdb_odbc_config-manifest.rc")
        .expect("Cannot read the resource file");
    fs::write(&resources, format!("{}\n{}", manifest, version_info()))
        .expect("Cannot write the resource file");
    embed_resource::compile(&resources);
}

/// The version that Windows shows in the properties of the file. An installer compares it when it updates the file.
fn version_info() -> String {
    let var = |name: &str| env::var(name).unwrap_or_default();
    let version = var("CARGO_PKG_VERSION");
    let numbers = format!("{},{},{},0",
        var("CARGO_PKG_VERSION_MAJOR"), var("CARGO_PKG_VERSION_MINOR"), var("CARGO_PKG_VERSION_PATCH"));
    format!(r#"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "DuckDB Labs"
            VALUE "FileDescription", "DuckDB ODBC Configuration"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "duckdb_odbc_config"
            VALUE "LegalCopyright", "Copyright 2025, DuckDB Labs"
            VALUE "OriginalFilename", "duckdb_odbc_config.exe"
            VALUE "ProductName", "DuckDB ODBC Configuration"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 0x4B0
    END
END
"#, numbers = numbers, version = version)
}
