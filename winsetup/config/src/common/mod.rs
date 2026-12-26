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

pub mod all_settings;
pub mod labels;
mod duckdb_setting;
mod config_error;
mod system;
pub mod registry;
pub mod settings_list;
mod text_input;

pub use all_settings::all_settings;
pub use all_settings::DUCKDB_VERSION;
pub use config_error::ConfigError;
pub use registry::DsnType;
pub use registry::RegistryDsn;
pub use duckdb_setting::DuckDbSetting;
pub use system::choose_file;
pub use system::copy_text;
pub use system::open_url;
pub use system::start_as_administrator;
pub use text_input::center_text;

use nwg_ui as ui;
