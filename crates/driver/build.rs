use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let unix = env::var("CARGO_CFG_UNIX").is_ok();

    let version = driver_version();
    let [major, minor, patch, revision] = version;
    // SQL_DRIVER_VER is "##.##.####" and optionally the version in the form of the driver
    println!(
        "cargo:rustc-env=SQL_DRIVER_VER={major:02}.{minor:02}.{:04} {major}.{minor}.{patch}.{revision}",
        patch * 100 + revision
    );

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
        add_version_info(version);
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

/// DuckDB's three numbers and the revision of the driver. CI and build_windows.py take it from scripts/driver_version.py,
/// other builds have the revision 0.
fn driver_version() -> [u32; 4] {
    println!("cargo:rerun-if-env-changed=DUCKDB_ODBC_VERSION");
    println!("cargo:rerun-if-changed=../../Cargo.lock");

    let lock = std::fs::read_to_string("../../Cargo.lock").expect("Cannot read Cargo.lock");
    let duckdb = duckdb_version(&lock);
    let given = env::var("DUCKDB_ODBC_VERSION").unwrap_or_default();
    if given.is_empty() {
        return [duckdb[0], duckdb[1], duckdb[2], 0];
    }
    let numbers: Result<Vec<u32>, _> = given.split('.').map(str::parse).collect();
    let version: [u32; 4] = numbers
        .ok()
        .and_then(|v| v.try_into().ok())
        .unwrap_or_else(|| panic!("DUCKDB_ODBC_VERSION must have four numbers: {given}"));
    assert_eq!(
        version[..3],
        duckdb,
        "DUCKDB_ODBC_VERSION is {given}, but Cargo.lock has another DuckDB"
    );
    version
}

/// It is encoded in the version of libduckdb-sys: 1.20100.0 has DuckDB 2.1.0.
fn duckdb_version(lock: &str) -> [u32; 3] {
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
    [encoded / 10_000, encoded / 100 % 100, encoded % 100]
}

/// The version that Windows shows in the properties of the DLL. The file version is 210.0.0.0 for DuckDB 2.1.0: installers
/// compare it, and the releases have had it in this form. The product version is the driver version as it is.
#[cfg(windows)]
fn add_version_info([major, minor, patch, revision]: [u32; 4]) {
    use std::{fs, path::Path};

    let template = "duckdb_odbc.rc.in";
    println!("cargo:rerun-if-changed={template}");
    let file = format!("{major}{minor}{patch}.{revision}.0.0");
    let product = format!("{major}.{minor}.{patch}.{revision}");
    let resource = fs::read_to_string(template)
        .expect("Cannot read the resource template")
        .replace("${FILE_COMMA_VERSION}", &file.replace('.', ","))
        .replace("${FILE_DOT_VERSION}", &file)
        .replace("${PRODUCT_COMMA_VERSION}", &product.replace('.', ","))
        .replace("${PRODUCT_DOT_VERSION}", &product);
    let path = Path::new(&env::var("OUT_DIR").unwrap()).join("duckdb_odbc.rc");
    fs::write(&path, resource).expect("Cannot write the resource file");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_required()
        .expect("Cannot compile the resource file");
}
