use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let unix = env::var("CARGO_CFG_UNIX").is_ok();

    // A driver loaded next to a driver manager must call its own SQL* functions, not the manager's.
    if target_os == "linux" {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-Bsymbolic");
    }

    // The installer library reads the DSN entries of odbc.ini (SQLGetPrivateProfileString).
    if target_os == "windows" {
        // odbccp32 is a static library in part, and that part needs the other two.
        println!("cargo:rustc-link-lib=odbccp32");
        println!("cargo:rustc-link-lib=user32");
        println!("cargo:rustc-link-lib=legacy_stdio_definitions");
        #[cfg(windows)]
        add_version_info();
    } else if unix {
        println!("cargo:rerun-if-env-changed=ODBCINST_LIB_DIR");
        println!("cargo:rerun-if-env-changed=ODBCINST_STATIC");
        if let Ok(dir) = env::var("ODBCINST_LIB_DIR") {
            println!("cargo:rustc-link-search=native={dir}");
        }
        // A static unixODBC keeps the macOS driver free of a Homebrew dependency.
        let kind = if env::var_os("ODBCINST_STATIC").is_some() {
            "static="
        } else {
            ""
        };
        println!("cargo:rustc-link-lib={kind}odbcinst");
    }
}

/// The version that Windows shows in the properties of the DLL, 210.00.00.00 for DuckDB 2.1.0. Installers compare it when
/// they update the file, so a later DuckDB must not get a lower one.
#[cfg(windows)]
fn add_version_info() {
    use std::{fs, path::Path};

    let template = "duckdb_odbc.rc.in";
    let lock = "../../Cargo.lock";
    println!("cargo:rerun-if-changed={template}");
    println!("cargo:rerun-if-changed={lock}");

    let engine = engine_version(&fs::read_to_string(lock).expect("Cannot read Cargo.lock"));
    let resource = fs::read_to_string(template)
        .expect("Cannot read the resource template")
        .replace("${DUCKDB_WIN_COMMA_VERSION}", &format!("{engine},00,00,00"))
        .replace("${DUCKDB_WIN_DOT_VERSION}", &format!("{engine}.00.00.00"));
    let path = Path::new(&env::var("OUT_DIR").unwrap()).join("duckdb_odbc.rc");
    fs::write(&path, resource).expect("Cannot write the resource file");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_required()
        .expect("Cannot compile the resource file");
}

/// The numbers of the DuckDB version without dots. It is encoded in the version of libduckdb-sys: 1.20100.0 has DuckDB
/// 2.1.0.
#[cfg(windows)]
fn engine_version(lock: &str) -> String {
    let encoded: u32 = lock
        .lines()
        .skip_while(|line| *line != "name = \"libduckdb-sys\"")
        .nth(1)
        .and_then(|line| {
            line.strip_prefix("version = \"")?
                .split('.')
                .nth(1)?
                .parse()
                .ok()
        })
        .expect("Cannot find the version of libduckdb-sys in Cargo.lock");
    format!(
        "{}{}{}",
        encoded / 10_000,
        encoded / 100 % 100,
        encoded % 100
    )
}
