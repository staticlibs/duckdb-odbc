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

//! Gets the list of settings from a specified version of DuckDB when the application is built.
//!
//! Environment variables:
//!
//! - `DUCKDB_VERSION`: a released version, `1.4.3` or `v1.4.3`. Its command line client is downloaded and asked.
//! - `DUCKDB_CLI`: the path to a local command line client, which is asked instead. If `DUCKDB_VERSION` is set too,
//!   the versions must be the same.
//! - `DUCKDB_SETTINGS_SAVE=1`: writes the list to `resources/duckdb_settings.json`
//!
//! Without the first two the list comes from `resources/duckdb_settings.json`, so the build works offline.

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

const SAVED_LIST: &str = "resources/duckdb_settings.json";
const RELEASES_URL: &str = "https://github.com/duckdb/duckdb/releases/download";
const QUERY: &str = "select version() as version, name, value, input_type, description from duckdb_settings()";

/// The command line client changes these settings when it starts: name, its value, the value in the ODBC driver
const CLIENT_VALUES: [(&str, &str, &str); 6] = [
    ("active_grammar_extensions", "[shell]", "[]"),
    ("duckdb_api", "cli", "odbc"),
    ("enable_logging", "1", "false"),
    ("enable_logging", "true", "false"),
    ("logging_level", "WARNING", "INFO"),
    ("logging_sink", "shell_log_sink", "memory"),
];

/// These are derived from the number of CPU cores only once, when the database is opened
const CPU_VALUES: [&str; 2] = ["async_threads", "http_client_pool_capacity"];

type Res<T> = Result<T, String>;

pub struct Settings {
    version: String,
    settings: Vec<Setting>,
}

#[derive(Clone)]
struct Setting {
    name: String,
    value: String,
    input_type: String,
    description: String,
}

pub fn load() -> Res<Settings> {
    for name in &["DUCKDB_VERSION", "DUCKDB_CLI", "DUCKDB_SETTINGS_SAVE"] {
        println!("cargo:rerun-if-env-changed={}", name);
    }
    let version = match env_var("DUCKDB_VERSION") {
        Some(version) => Some(parse_version(&version)?),
        None => None
    };
    let settings = match (env_var("DUCKDB_CLI"), &version) {
        (Some(cli), _) => {
            println!("cargo:rerun-if-changed={}", cli);
            ask_client(Path::new(&cli))?
        },
        (None, Some(version)) => load_released(version)?,
        (None, None) => return Settings::from_json(&read(Path::new(SAVED_LIST))?)
    };
    if let Some(version) = version {
        if settings.version != version {
            return Err(format!("version {} is requested, but the client has {}", version, settings.version));
        }
    }
    if env_var("DUCKDB_SETTINGS_SAVE").map_or(false, |v| "1" == v) {
        write(Path::new(SAVED_LIST), &settings.to_json())?;
    }
    Ok(settings)
}

/// An empty variable is the same as a missing one, this is how CI passes an input that is not set
fn env_var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// The version is a part of a URL and of file names
fn parse_version(version: &str) -> Res<String> {
    let number = version.trim_start_matches('v');
    let parts: Vec<&str> = number.split('.').collect();
    if 3 == parts.len() && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        Ok(format!("v{}", number))
    } else {
        Err(format!("DUCKDB_VERSION must look like '1.4.3', it is '{}'", version))
    }
}

/// The list is kept in the build directory, so a version is downloaded once
fn load_released(version: &str) -> Res<Settings> {
    let out_dir = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?);
    let list = out_dir.join(format!("duckdb_settings-{}.json", version));
    if list.exists() {
        return Settings::from_json(&read(&list)?);
    }
    let dir = out_dir.join("duckdb-cli");
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove {}: {}", dir.display(), e))?;
    }
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    let settings = download_client(version, &dir).and_then(|cli| ask_client(&cli));
    // it is large, and only needed once
    let _ = fs::remove_dir_all(&dir);
    let settings = settings?;
    write(&list, &settings.to_json())?;
    Ok(settings)
}

fn download_client(version: &str, dir: &Path) -> Res<PathBuf> {
    let host = env::var("HOST").map_err(|e| e.to_string())?;
    let arm = host.starts_with("aarch64");
    // the client runs on the machine where the application is built
    let (platforms, exe) = if host.contains("windows") {
        // the first versions have no ARM build, Windows can run the other one
        (if arm { vec!("windows-arm64", "windows-amd64") } else { vec!("windows-amd64") }, "duckdb.exe")
    } else if host.contains("apple") {
        (vec!("osx-universal"), "duckdb")
    } else if host.contains("linux") {
        (if arm { vec!("linux-arm64", "linux-aarch64") } else { vec!("linux-amd64") }, "duckdb")
    } else {
        return Err(format!("there is no DuckDB client for {}, use DUCKDB_CLI", host));
    };

    let mut errors = String::new();
    for platform in platforms {
        // the archives have other names since version 2.0
        for archive in &[format!("duckdb-cli-{}.tar.gz", platform), format!("duckdb_cli-{}.zip", platform)] {
            let url = format!("{}/{}/{}", RELEASES_URL, version, archive);
            let downloaded = run(Command::new(system_tool("curl"))
                .args(&["--silent", "--show-error", "--location", "--fail", "--retry", "3", "--connect-timeout", "30"])
                .args(&["--proto", "=https", "--output", archive.as_str(), url.as_str()])
                .current_dir(dir));
            if let Err(e) = downloaded {
                let _ = write!(errors, "\n  {}: {}", url, e);
                continue;
            }
            // tar of Windows and macOS reads zip files too, tar of Linux does not
            if archive.ends_with(".zip") && host.contains("linux") {
                run(Command::new("unzip").args(&["-q", archive.as_str(), exe]).current_dir(dir))?;
            } else {
                run(Command::new(system_tool("tar")).args(&["-xf", archive.as_str(), exe]).current_dir(dir))?;
            }
            return Ok(dir.join(exe));
        }
    }
    Err(format!("cannot download the client of DuckDB {}:{}", version, errors))
}

/// Git for Windows brings its own `tar`, which understands neither zip files nor drive letters
fn system_tool(name: &str) -> PathBuf {
    if let Some(root) = env::var_os("SystemRoot") {
        let tool = Path::new(&root).join("System32").join(format!("{}.exe", name));
        if tool.exists() {
            return tool;
        }
    }
    PathBuf::from(name)
}

fn run(command: &mut Command) -> Res<String> {
    let name = command.get_program().to_string_lossy().to_string();
    let output = command.output().map_err(|e| format!("cannot run {}: {}", name, e))?;
    if output.status.success() {
        String::from_utf8(output.stdout).map_err(|e| format!("{}: {}", name, e))
    } else {
        Err(format!("{} failed, {}, {}", name, output.status, String::from_utf8_lossy(&output.stderr).trim()))
    }
}

/// Default values that depend on this machine are replaced with a description. To find them, the client is asked again
/// with another number of threads and with another memory limit: everything that changes together with them is replaced.
fn ask_client(cli: &Path) -> Res<Settings> {
    let mut settings = query(cli, "")?;
    let threads = settings.value("threads").unwrap_or("").to_string();
    let other_threads = threads.parse::<u32>().map(|n| n + 1).unwrap_or(3);
    let memory = settings.value("memory_limit").unwrap_or("").to_string();
    let by_threads = query(cli, &format!("set threads = {}; ", other_threads))?;
    let by_memory = query(cli, "set memory_limit = '1234MB'; ")?;

    let home = env::var("USERPROFILE").or_else(|_| env::var("HOME")).unwrap_or_default();
    for s in &mut settings.settings {
        if by_threads.value(&s.name) != Some(s.value.as_str()) || CPU_VALUES.contains(&s.name.as_str()) {
            s.value = if s.value == threads { "number of CPU cores" } else { "depends on the number of CPU cores" }.into();
        } else if by_memory.value(&s.name) != Some(s.value.as_str()) {
            s.value = if s.value == memory { "80% of RAM" } else { "depends on the size of RAM" }.into();
        } else if "TimeZone" == s.name {
            s.value = "time zone of the system".into();
        } else if !home.is_empty() && s.value.starts_with(&home) {
            s.value = format!("~{}", s.value[home.len()..].replace('\\', "/"));
        } else if let Some((_, _, value)) = CLIENT_VALUES.iter().find(|(n, v, _)| *n == s.name && *v == s.value) {
            s.value = value.to_string();
        } else if "BOOLEAN" == s.input_type && ("0" == s.value || "1" == s.value) {
            s.value = if "1" == s.value { "true" } else { "false" }.into();
        }
    }
    Ok(settings)
}

fn query(cli: &Path, prefix: &str) -> Res<Settings> {
    // an empty file, so the .duckdbrc of the user has no influence
    let init = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?).join("empty.sql");
    write(&init, "")?;
    let json = run(Command::new(cli)
        .arg("-init").arg(&init)
        .args(&["-json", ":memory:"])
        .arg(format!("{}{}", prefix, QUERY))
        // the client prints another format if it is started by a coding agent
        .env_remove("AI_AGENT"))?;
    let rows: Value = serde_json::from_str(&json).map_err(|e| format!("unexpected output of the client: {}", e))?;
    let version = text(&rows[0], "version")?;
    Settings::new(version, &rows)
}

fn text(row: &Value, name: &str) -> Res<String> {
    match &row[name] {
        Value::String(s) => Ok(s.clone()),
        Value::Null if "value" == name => Ok(String::new()),
        other => Err(format!("unexpected {}: {}", name, other))
    }
}

impl Settings {
    fn new(version: String, rows: &Value) -> Res<Self> {
        let rows = rows.as_array().ok_or("the list of settings is not an array")?;
        // sorted, and without duplicates
        let mut settings = BTreeMap::new();
        for row in rows {
            let setting = Setting {
                name: text(row, "name")?,
                // NULL is a missing value
                value: Some(text(row, "value")?).filter(|v| "NULL" != v).unwrap_or_default(),
                input_type: text(row, "input_type")?,
                description: text(row, "description")?,
            };
            settings.insert(setting.name.to_lowercase(), setting);
        }
        if settings.is_empty() {
            return Err("the list of settings is empty".into());
        }
        Ok(Self { version, settings: settings.into_iter().map(|(_, s)| s).collect() })
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.settings.iter().find(|s| s.name == name).map(|s| s.value.as_str())
    }

    fn from_json(json: &str) -> Res<Self> {
        let list: Value = serde_json::from_str(json).map_err(|e| format!("the saved list is not valid: {}", e))?;
        Self::new(text(&list, "version")?, &list["settings"])
    }

    /// One setting per line, so that changes between versions are easy to see
    fn to_json(&self) -> String {
        let quoted = |s: &str| Value::from(s).to_string();
        let rows: Vec<String> = self.settings.iter()
            .map(|s| format!("    {{\"name\": {}, \"value\": {}, \"input_type\": {}, \"description\": {}}}",
                quoted(&s.name), quoted(&s.value), quoted(&s.input_type), quoted(&s.description)))
            .collect();
        format!("{{\n  \"version\": {},\n  \"settings\": [\n{}\n  ]\n}}\n", quoted(&self.version), rows.join(",\n"))
    }

    pub fn to_rust(&self) -> String {
        let mut res = format!("pub const DUCKDB_VERSION: &str = {:?};\n\n", self.version);
        res.push_str("/// Name, default value, type, description\n");
        let _ = writeln!(res, "const SETTINGS: [(&str, &str, &str, &str); {}] = [", self.settings.len());
        for s in &self.settings {
            let _ = writeln!(res, "    ({:?}, {:?}, {:?}, {:?}),", s.name, s.value, s.input_type, s.description);
        }
        res.push_str("];\n");
        res
    }
}

fn read(path: &Path) -> Res<String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path.display(), e))
}

fn write(path: &Path, text: &str) -> Res<()> {
    fs::write(path, text).map_err(|e| format!("cannot write {}: {}", path.display(), e))
}
