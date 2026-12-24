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

use std::fmt;
use std::io;

use super::*;

use winreg::RegKey;
use winreg::enums;

pub const DRIVER_KEY_PATH: &str = "SOFTWARE\\ODBC\\ODBCINST.INI\\DuckDB Driver";
pub const ODBC_INI_SUBPATH: &str = "SOFTWARE\\ODBC\\ODBC.INI";
pub const DRIVER_SETTING_NAME: &str = "Driver";
pub const DATABASE_SETTING_NAME: &str = "database";
pub const DATABASE_SETTING_DESCRIPTION: &str = "Path to the database file";
pub const SESSION_INIT_SQL_FILE_SETTING_NAME: &str = "session_init_sql_file";
pub const SESSION_INIT_SQL_FILE_SETTING_DESCRIPTION: &str = "Path to the session init SQL file";
pub const DS_LISTING_SUBPATH: &str = "ODBC Data Sources";
pub const DRIVER_LISTING_LABEL: &str = "DuckDB Driver";

/// SQL_MAX_DSN_LENGTH
const MAX_DSN_NAME_LEN: usize = 32;
/// See SQLValidDSN. The equals sign separates the name from the driver in odbc.ini.
const INVALID_DSN_NAME_CHARS: &str = "[]{}(),;?*=!@\\";
/// The driver reads a value to a buffer of 256 characters, the last one is the terminating null
const MAX_VALUE_LEN: usize = 255;

#[derive(Debug, Clone)]
pub struct RegistrySetting {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DsnType {
    USER,
    SYSTEM,
}

impl DsnType {
    fn root(self) -> Root {
        match self {
            DsnType::USER => Root::HKCU,
            DsnType::SYSTEM => Root::HKLM,
        }
    }
}

impl fmt::Display for DsnType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DsnType::USER => "User",
            DsnType::SYSTEM => "System",
        })
    }
}

#[derive(Debug, Clone)]
pub struct RegistryDsn {
    pub name: String,
    pub dsn_type: DsnType,
    pub settings: Vec<RegistrySetting>,
}

impl RegistryDsn {
    /// The names of registry values are not case-sensitive
    pub fn setting(&self, name: &str) -> Option<&RegistrySetting> {
        self.settings.iter().find(|s| same_name(&s.name, name))
    }
}

impl Default for RegistryDsn {
    fn default() -> Self {
        Self {
            name: "".to_string(),
            dsn_type: DsnType::USER,
            settings: vec!(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Root {
    HKLM,
    HKCU,
}

pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn duckdb_driver_path() -> Result<String, ConfigError> {
    let driver_key = match open_root(Root::HKLM)?.open_subkey(DRIVER_KEY_PATH) {
        Ok(key) => key,
        Err(e) => return Err(ConfigError::from_string(format!(
            "DuckDB Driver not found in registry, path: 'HKLM\\{}', message: {}", DRIVER_KEY_PATH, e)))
    };
    match driver_key.get_value(DRIVER_SETTING_NAME) {
        Ok(path) => Ok(path),
        Err(e) => Err(ConfigError::from_string(format!(
            "Error reading the 'Driver' value from registry key: 'HKLM\\{}', message: {}", DRIVER_KEY_PATH, e)))
    }
}

/// The data sources of the DuckDB driver. The ones that cannot be read are skipped.
pub fn list_duckdb_dsns() -> Result<Vec<RegistryDsn>, ConfigError> {
    let driver_path = duckdb_driver_path()?;
    let mut res = list_dsns(DsnType::SYSTEM, &driver_path)?;
    res.extend(list_dsns(DsnType::USER, &driver_path)?);
    Ok(res)
}

fn list_dsns(dsn_type: DsnType, driver_path: &str) -> Result<Vec<RegistryDsn>, ConfigError> {
    // the key does not exist until the first data source is created
    let odbc_ini_key = match open_optional(dsn_type.root(), ODBC_INI_SUBPATH, enums::KEY_READ)? {
        Some(key) => key,
        None => return Ok(vec!())
    };
    let listing_key = odbc_ini_key.open_subkey(DS_LISTING_SUBPATH).ok();

    let mut res = vec!();
    for name in odbc_ini_key.enum_keys().filter_map(|r| r.ok()) {
        let settings = match odbc_ini_key.open_subkey(&name) {
            Ok(dsn_key) => read_values(&dsn_key),
            Err(_) => continue
        };
        let dsn = RegistryDsn { name, dsn_type, settings };
        let dsn_driver = match dsn.setting(DRIVER_SETTING_NAME) {
            Some(driver) => &driver.value,
            None => continue
        };
        // the path is different if the driver was installed again to another directory
        let listed = listing_key.as_ref()
            .and_then(|key| key.get_value::<String, _>(&dsn.name).ok())
            .map_or(false, |label| same_name(&label, DRIVER_LISTING_LABEL));
        if listed || same_name(dsn_driver, driver_path) {
            res.push(dsn);
        }
    }
    Ok(res)
}

fn read_values(key: &RegKey) -> Vec<RegistrySetting> {
    key.enum_values()
        .filter_map(|r| r.ok())
        // the default value of the key has no name
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, rval)| RegistrySetting { name, value: rval.to_string() })
        .collect()
}

pub fn check_dsn_name(name: &str) -> Result<(), ConfigError> {
    if name.trim().is_empty() {
        return Err(ConfigError::from("The name of the data source is empty"));
    }
    if name.encode_utf16().count() > MAX_DSN_NAME_LEN {
        return Err(ConfigError::from_string(format!(
            "The name of the data source is longer than {} characters", MAX_DSN_NAME_LEN)));
    }
    if name.chars().any(|c| c.is_control() || INVALID_DSN_NAME_CHARS.contains(c)) {
        return Err(ConfigError::from_string(format!(
            "The name of the data source cannot have the characters: {}", INVALID_DSN_NAME_CHARS)));
    }
    if same_name(name, DS_LISTING_SUBPATH) || same_name(name, "ODBC File DSN") {
        return Err(ConfigError::from("This name is reserved by ODBC"));
    }
    Ok(())
}

fn check_value(name: &str, value: &str) -> Result<(), ConfigError> {
    let len = value.encode_utf16().count();
    if len > MAX_VALUE_LEN {
        return Err(ConfigError::from_string(format!(
            "The value of '{}' has {} characters, the driver can only read {}", name, len, MAX_VALUE_LEN)));
    }
    Ok(())
}

pub fn create_dsn(dsn_type: DsnType, name: &str, database: &str, session_init_sql_file: &str) -> Result<(), ConfigError> {
    // everything is checked before the registry is changed
    check_dsn_name(name)?;
    check_value(DATABASE_SETTING_NAME, database)?;
    check_value(SESSION_INIT_SQL_FILE_SETTING_NAME, session_init_sql_file)?;
    let driver_path = duckdb_driver_path()?;

    let (odbc_ini_key, _) = open_root(dsn_type.root())?
        .create_subkey_with_flags(ODBC_INI_SUBPATH, enums::KEY_READ | enums::KEY_WRITE)
        .map_err(|e| write_error(dsn_type, ODBC_INI_SUBPATH, e))?;
    let (dsn_key, disposition) = odbc_ini_key.create_subkey(name)
        .map_err(|e| write_error(dsn_type, name, e))?;
    if enums::RegDisposition::REG_OPENED_EXISTING_KEY == disposition {
        return Err(ConfigError::from_string(format!(
            "Data source already exists, name: {}", name)));
    }

    let write_all = || -> io::Result<()> {
        dsn_key.set_value(DRIVER_SETTING_NAME, &driver_path)?;
        dsn_key.set_value(DATABASE_SETTING_NAME, &database)?;
        if !session_init_sql_file.is_empty() {
            dsn_key.set_value(SESSION_INIT_SQL_FILE_SETTING_NAME, &session_init_sql_file)?;
        }
        let (listing_key, _) = odbc_ini_key.create_subkey(DS_LISTING_SUBPATH)?;
        listing_key.set_value(name, &DRIVER_LISTING_LABEL)
    };
    write_all().map_err(|e| {
        // no half of a data source is left behind
        let _ = odbc_ini_key.delete_subkey_all(name);
        write_error(dsn_type, name, e)
    })
}

/// Parts of the data source that are already missing are not an error
pub fn delete_dsn(dsn_type: DsnType, name: &str) -> Result<(), ConfigError> {
    // an empty path means the parent key
    if name.is_empty() || same_name(name, DS_LISTING_SUBPATH) {
        return Err(ConfigError::from("Invalid name of the data source"));
    }
    let odbc_ini_key = open_root(dsn_type.root())?
        .open_subkey_with_flags(ODBC_INI_SUBPATH, enums::KEY_READ | enums::KEY_WRITE)
        .map_err(|e| write_error(dsn_type, ODBC_INI_SUBPATH, e))?;
    optional(odbc_ini_key.delete_subkey_all(name))
        .map_err(|e| write_error(dsn_type, name, e))?;
    let listing_key = optional(odbc_ini_key.open_subkey_with_flags(DS_LISTING_SUBPATH, enums::KEY_SET_VALUE))
        .map_err(|e| write_error(dsn_type, DS_LISTING_SUBPATH, e))?;
    if let Some(key) = listing_key {
        optional(key.delete_value(name))
            .map_err(|e| write_error(dsn_type, DS_LISTING_SUBPATH, e))?;
    }
    Ok(())
}

pub fn set_dsn_value(dsn_type: DsnType, dsn_name: &str, st_name: &str, value: &str) -> Result<(), ConfigError> {
    check_value(st_name, value)?;
    open_dsn_for_write(dsn_type, dsn_name)?
        .set_value(st_name, &value)
        .map_err(|e| write_error(dsn_type, dsn_name, e))
}

pub fn delete_dsn_value(dsn_type: DsnType, dsn_name: &str, st_name: &str) -> Result<(), ConfigError> {
    optional(open_dsn_for_write(dsn_type, dsn_name)?.delete_value(st_name))
        .map(|_| ())
        .map_err(|e| write_error(dsn_type, dsn_name, e))
}

/// System data sources can only be changed by an administrator
pub fn can_change_system_dsns() -> bool {
    open_root(Root::HKLM)
        .map(|root| root.open_subkey_with_flags("SOFTWARE\\ODBC", enums::KEY_READ | enums::KEY_WRITE).is_ok())
        .unwrap_or(false)
}

fn open_dsn_for_write(dsn_type: DsnType, dsn_name: &str) -> Result<RegKey, ConfigError> {
    let path = format!("{}\\{}", ODBC_INI_SUBPATH, dsn_name);
    open_root(dsn_type.root())?
        .open_subkey_with_flags(&path, enums::KEY_SET_VALUE)
        .map_err(|e| write_error(dsn_type, &path, e))
}

fn open_optional(root: Root, path: &str, perms: u32) -> Result<Option<RegKey>, ConfigError> {
    optional(open_root(root)?.open_subkey_with_flags(path, perms))
        .map_err(|e| ConfigError::from_string(format!(
            "Cannot open registry key, path: '{:?}\\{}', message: {}", root, path, e)))
}

fn optional<T>(res: io::Result<T>) -> io::Result<Option<T>> {
    match res {
        Ok(value) => Ok(Some(value)),
        Err(e) if io::ErrorKind::NotFound == e.kind() => Ok(None),
        Err(e) => Err(e)
    }
}

fn write_error(dsn_type: DsnType, path: &str, e: io::Error) -> ConfigError {
    if DsnType::SYSTEM == dsn_type && io::ErrorKind::PermissionDenied == e.kind() {
        return ConfigError::from(
            "Only an administrator can change System data sources. Use 'File > Restart as Administrator' and try again");
    }
    ConfigError::from_string(format!("Cannot change registry key, path: '{:?}\\...\\{}', message: {}",
        dsn_type.root(), path, e))
}

#[cfg(not(test))]
fn open_root(root: Root) -> Result<RegKey, ConfigError> {
    Ok(RegKey::predef(match root {
        Root::HKLM => enums::HKEY_LOCAL_MACHINE,
        Root::HKCU => enums::HKEY_CURRENT_USER,
    }))
}

#[cfg(test)]
use tests::open_root;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const DRIVER_PATH: &str = "C:\\Program Files\\DuckDB\\duckdb_odbc.dll";

    /// Both roots are redirected to a key of the test, so the real data sources are not touched
    pub(super) fn open_root(root: Root) -> Result<RegKey, ConfigError> {
        let path = format!("{}\\{:?}", test_path(), root);
        Ok(RegKey::predef(enums::HKEY_CURRENT_USER).create_subkey(path)?.0)
    }

    fn test_path() -> String {
        // tests run in their own threads. The threads of the application have no names, only one test uses them.
        let thread = std::thread::current();
        let test = thread.name().filter(|n| !n.contains("gui_test")).unwrap_or("gui").replace("::", "_");
        format!("Software\\duckdb_odbc_config_test_{}_{}", std::process::id(), test)
    }

    pub(crate) struct TestRegistry;

    impl TestRegistry {
        pub(crate) fn new() -> Self {
            let driver = open_root(Root::HKLM).unwrap().create_subkey(DRIVER_KEY_PATH).unwrap().0;
            driver.set_value(DRIVER_SETTING_NAME, &DRIVER_PATH).unwrap();
            Self
        }

        fn odbc_ini(&self, root: Root) -> RegKey {
            open_root(root).unwrap().create_subkey(ODBC_INI_SUBPATH).unwrap().0
        }
    }

    impl Drop for TestRegistry {
        fn drop(&mut self) {
            let _ = RegKey::predef(enums::HKEY_CURRENT_USER).delete_subkey_all(test_path());
        }
    }

    fn names(dsns: &[RegistryDsn]) -> Vec<String> {
        dsns.iter().map(|d| format!("{}:{}", d.dsn_type, d.name)).collect()
    }

    #[test]
    fn dsn_is_created_and_deleted() {
        let reg = TestRegistry::new();
        assert!(list_duckdb_dsns().unwrap().is_empty());

        create_dsn(DsnType::USER, "one", "C:\\one.db", "").unwrap();
        create_dsn(DsnType::SYSTEM, "one", ":memory:", "C:\\init.sql").unwrap();
        let dsns = list_duckdb_dsns().unwrap();
        assert_eq!(names(&dsns), ["System:one", "User:one"]);
        assert_eq!(dsns[1].setting("DATABASE").unwrap().value, "C:\\one.db");
        assert!(dsns[1].setting(SESSION_INIT_SQL_FILE_SETTING_NAME).is_none());
        assert_eq!(dsns[0].setting(SESSION_INIT_SQL_FILE_SETTING_NAME).unwrap().value, "C:\\init.sql");
        assert_eq!(dsns[0].setting(DRIVER_SETTING_NAME).unwrap().value, DRIVER_PATH);
        let listing = reg.odbc_ini(Root::HKCU).open_subkey(DS_LISTING_SUBPATH).unwrap();
        assert_eq!(listing.get_value::<String, _>("one").unwrap(), DRIVER_LISTING_LABEL);

        delete_dsn(DsnType::USER, "one").unwrap();
        assert_eq!(names(&list_duckdb_dsns().unwrap()), ["System:one"]);
        assert!(listing.get_value::<String, _>("one").is_err());
        // nothing is left to delete
        delete_dsn(DsnType::USER, "one").unwrap();
        assert!(delete_dsn(DsnType::SYSTEM, "").is_err());
        assert_eq!(names(&list_duckdb_dsns().unwrap()), ["System:one"]);
    }

    #[test]
    fn existing_dsn_is_not_changed() {
        let _reg = TestRegistry::new();
        create_dsn(DsnType::USER, "one", "C:\\one.db", "").unwrap();
        assert!(create_dsn(DsnType::USER, "ONE", "C:\\two.db", "").is_err());
        let dsns = list_duckdb_dsns().unwrap();
        assert_eq!(names(&dsns), ["User:one"]);
        assert_eq!(dsns[0].setting("database").unwrap().value, "C:\\one.db");
    }

    #[test]
    fn nothing_is_created_without_driver() {
        let reg = TestRegistry::new();
        open_root(Root::HKLM).unwrap().delete_subkey_all(DRIVER_KEY_PATH).unwrap();
        assert!(create_dsn(DsnType::USER, "one", "C:\\one.db", "").is_err());
        assert_eq!(reg.odbc_ini(Root::HKCU).enum_keys().count(), 0);
        assert!(list_duckdb_dsns().is_err());
    }

    #[test]
    fn values_are_set_and_deleted() {
        let _reg = TestRegistry::new();
        create_dsn(DsnType::USER, "one", "C:\\one.db", "").unwrap();
        set_dsn_value(DsnType::USER, "one", "threads", "4").unwrap();
        assert!(set_dsn_value(DsnType::USER, "one", "threads", &"4".repeat(256)).is_err());
        assert!(set_dsn_value(DsnType::USER, "two", "threads", "4").is_err());
        assert_eq!(list_duckdb_dsns().unwrap()[0].setting("Threads").unwrap().value, "4");
        delete_dsn_value(DsnType::USER, "one", "threads").unwrap();
        delete_dsn_value(DsnType::USER, "one", "threads").unwrap();
        assert!(list_duckdb_dsns().unwrap()[0].setting("threads").is_none());
    }

    #[test]
    fn only_dsns_of_the_driver_are_listed() {
        let reg = TestRegistry::new();
        let ini = reg.odbc_ini(Root::HKCU);
        let listing = ini.create_subkey(DS_LISTING_SUBPATH).unwrap().0;
        let add = |name: &str, driver_value: &str, driver: &str| {
            ini.create_subkey(name).unwrap().0.set_value(driver_value, &driver.to_string()).unwrap();
        };
        add("other", "Driver", "C:\\other.dll");
        add("upper", "DRIVER", &DRIVER_PATH.to_uppercase());
        add("moved", "Driver", "D:\\old\\duckdb_odbc.dll");
        listing.set_value("moved", &DRIVER_LISTING_LABEL).unwrap();
        ini.create_subkey("empty").unwrap();
        let mut res = names(&list_duckdb_dsns().unwrap());
        res.sort();
        assert_eq!(res, ["User:moved", "User:upper"]);
    }

    #[test]
    fn dsn_names_are_checked() {
        for name in &["one", "DuckDB in-memory", "\u{444}\u{44b}", &"x".repeat(32)] {
            assert!(check_dsn_name(name).is_ok(), "{}", name);
        }
        for name in &["", "  ", "a\\b", "a=b", "{a}", "a;b", "a\nb", "odbc data sources", &"x".repeat(33)] {
            assert!(check_dsn_name(name).is_err(), "{}", name);
        }
    }
}
