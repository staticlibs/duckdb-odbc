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

use super::*;

// DUCKDB_VERSION and SETTINGS, see build/duckdb_settings.rs
include!(concat!(env!("OUT_DIR"), "/duckdb_settings.rs"));

pub fn all_settings() -> Vec<DuckDbSetting> {
    SETTINGS.iter()
        .map(|(name, value, input_type, description)| DuckDbSetting::new(name, value, input_type, description))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_of_settings_is_complete() {
        assert!(DUCKDB_VERSION.starts_with('v'));
        let settings = all_settings();
        assert!(settings.len() > 100, "{}", settings.len());
        for name in &["access_mode", "memory_limit", "threads"] {
            assert!(settings.iter().any(|s| s.name == *name && !s.description.is_empty()), "{}", name);
        }
        assert!(settings.iter().any(|s| "BOOLEAN" == s.input_type && "true" == s.default_value));
    }
}
