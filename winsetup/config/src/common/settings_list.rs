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

//! The contents of the main window: everything here works without the window and the registry

use std::cmp::Ordering;

use wildmatch::WildMatch;

use super::*;
use super::registry::same_name;

/// Settings that only the ODBC driver knows. They are not in `duckdb_settings()`.
const DRIVER_SETTINGS: [(&str, &str, &str); 2] = [
    (registry::DATABASE_SETTING_NAME, ":memory:", registry::DATABASE_SETTING_DESCRIPTION),
    (registry::SESSION_INIT_SQL_FILE_SETTING_NAME, "", registry::SESSION_INIT_SQL_FILE_SETTING_DESCRIPTION),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    DsnValue,
    DefaultValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortOrder {
    pub column: SortColumn,
    pub ascending: bool,
}

impl SortOrder {
    /// The order after a click on the header of the column
    pub fn click(self, column: SortColumn) -> Self {
        Self {
            column,
            ascending: column != self.column || !self.ascending,
        }
    }
}

/// The settings that are in the data source are at the top
impl Default for SortOrder {
    fn default() -> Self {
        Self {
            column: SortColumn::DsnValue,
            ascending: true,
        }
    }
}

/// All known settings, together with everything that is set in the data source
pub fn dsn_settings(dsn: &RegistryDsn) -> Vec<DuckDbSetting> {
    let mut res: Vec<DuckDbSetting> = DRIVER_SETTINGS.iter()
        .map(|(name, value, description)| DuckDbSetting::new(name, value, "VARCHAR", description))
        .collect();
    res.extend(all_settings());
    for rs in &dsn.settings {
        if same_name(&rs.name, registry::DRIVER_SETTING_NAME) {
            continue;
        }
        match res.iter_mut().find(|s| same_name(&s.name, &rs.name)) {
            Some(st) => st.dsn_value = rs.value.clone(),
            None => {
                let mut st = DuckDbSetting::new(&rs.name, "", "VARCHAR", "");
                st.dsn_value = rs.value.clone();
                res.push(st);
            }
        }
    }
    res
}

pub fn sort_settings(settings: &mut [DuckDbSetting], order: SortOrder) {
    settings.sort_by_cached_key(|s| s.name.to_lowercase());
    // the sort is stable, equal values stay in the order of their names
    let compare = |a: &str, b: &str| {
        let res = a.to_lowercase().cmp(&b.to_lowercase());
        if order.ascending { res } else { res.reverse() }
    };
    settings.sort_by(|a, b| match order.column {
        SortColumn::Name => compare(&a.name, &b.name),
        SortColumn::DefaultValue => compare(&a.default_value, &b.default_value),
        // empty values are at the end in both directions
        SortColumn::DsnValue => match (a.dsn_value.is_empty(), b.dsn_value.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => compare(&a.dsn_value, &b.dsn_value),
        }
    });
}

/// The filter is a part of the name, or a pattern for the whole name if it has `*` or `?`
pub fn filter_matches(filter: &str, name: &str) -> bool {
    let filter = filter.trim().to_lowercase();
    let name = name.to_lowercase();
    if filter.contains(|c| '*' == c || '?' == c) {
        WildMatch::new(&filter).matches(&name)
    } else {
        name.contains(&filter)
    }
}

/// Braces are only used if they are necessary, because the driver does not remove them
pub fn connection_string(dsn_name: &str) -> String {
    if dsn_name.contains(|c| "[]{}(),;?*=!@".contains(c)) || dsn_name.trim() != dsn_name {
        format!("DSN={{{}}};", dsn_name.replace('}', "}}"))
    } else {
        format!("DSN={};", dsn_name)
    }
}

/// The names for the list. A user and a system data source can have the same name.
pub fn dsn_labels(dsns: &[RegistryDsn]) -> Vec<String> {
    dsns.iter()
        .map(|dsn| {
            let duplicate = dsns.iter().filter(|d| same_name(&d.name, &dsn.name)).count() > 1;
            if duplicate {
                format!("{} ({})", dsn.name, dsn.dsn_type)
            } else {
                dsn.name.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dsn(name: &str, dsn_type: DsnType, settings: &[(&str, &str)]) -> RegistryDsn {
        RegistryDsn {
            name: name.to_string(),
            dsn_type,
            settings: settings.iter()
                .map(|(name, value)| registry::RegistrySetting { name: name.to_string(), value: value.to_string() })
                .collect()
        }
    }

    fn names(settings: &[DuckDbSetting]) -> Vec<&str> {
        settings.iter().map(|s| s.name.as_str()).collect()
    }

    fn sorted(column: SortColumn, ascending: bool) -> Vec<String> {
        let mut settings = vec!(
            DuckDbSetting::new("b", "2", "", ""),
            DuckDbSetting::new("C", "1", "", ""),
            DuckDbSetting::new("a", "1", "", ""),
            DuckDbSetting::new("d", "3", "", ""),
        );
        settings[0].dsn_value = "x".to_string();
        settings[3].dsn_value = "Y".to_string();
        sort_settings(&mut settings, SortOrder { column, ascending });
        names(&settings).iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn dsn_values_are_merged() {
        let settings = dsn_settings(&dsn("one", DsnType::USER, &[
            ("Driver", "duckdb_odbc.dll"), ("DATABASE", "one.db"), ("Threads", "4"), ("custom", "1")]));
        let find = |name: &str| settings.iter().find(|s| s.name == name);
        assert!(find("Driver").is_none());
        assert_eq!(find("database").unwrap().dsn_value, "one.db");
        assert_eq!(find("threads").unwrap().dsn_value, "4");
        assert_eq!(find("custom").unwrap().dsn_value, "1");
        assert_eq!(find("session_init_sql_file").unwrap().dsn_value, "");
        assert_eq!(settings.iter().filter(|s| !s.dsn_value.is_empty()).count(), 3);
    }

    #[test]
    fn settings_are_sorted() {
        assert_eq!(sorted(SortColumn::Name, true), ["a", "b", "C", "d"]);
        assert_eq!(sorted(SortColumn::Name, false), ["d", "C", "b", "a"]);
        assert_eq!(sorted(SortColumn::DsnValue, true), ["b", "d", "a", "C"]);
        assert_eq!(sorted(SortColumn::DsnValue, false), ["d", "b", "a", "C"]);
        assert_eq!(sorted(SortColumn::DefaultValue, true), ["a", "C", "b", "d"]);
        assert_eq!(sorted(SortColumn::DefaultValue, false), ["d", "b", "a", "C"]);
    }

    #[test]
    fn second_click_reverses_the_order() {
        let order = SortOrder::default().click(SortColumn::Name);
        assert_eq!(order, SortOrder { column: SortColumn::Name, ascending: true });
        assert_eq!(order.click(SortColumn::Name), SortOrder { column: SortColumn::Name, ascending: false });
        assert_eq!(order.click(SortColumn::Name).click(SortColumn::DsnValue), SortOrder::default());
    }

    #[test]
    fn names_are_filtered() {
        assert!(filter_matches("", "TimeZone"));
        assert!(filter_matches(" timez ", "TimeZone"));
        assert!(filter_matches("zone", "TimeZone"));
        assert!(filter_matches("t*z?ne", "TimeZone"));
        assert!(!filter_matches("zone*", "TimeZone"));
        assert!(!filter_matches("threads", "TimeZone"));
    }

    #[test]
    fn connection_string_is_escaped() {
        assert_eq!(connection_string("DuckDB one"), "DSN=DuckDB one;");
        assert_eq!(connection_string("a;b}"), "DSN={a;b}}};");
    }

    #[test]
    fn labels_are_unique() {
        let dsns = [dsn("one", DsnType::SYSTEM, &[]), dsn("two", DsnType::SYSTEM, &[]), dsn("One", DsnType::USER, &[])];
        assert_eq!(dsn_labels(&dsns), ["one (System)", "two", "One (User)"]);
    }
}
