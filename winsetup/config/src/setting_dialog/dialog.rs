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
use nwg::EventData;

const DESCRIPTION_LINE_CHARS: usize = 65;
/// The window has enough space for this number of lines, it is made higher for longer descriptions
const DESCRIPTION_LINES: usize = 2;
const DESCRIPTION_LINE_HEIGHT: u32 = 17;

#[derive(Default)]
pub struct SettingDialog {
    pub(super) c: SettingDialogControls,

    args: SettingDialogArgs,
    result: SettingDialogResult,
}

impl SettingDialog {
    pub(super) fn on_apply_button(&mut self, _: nwg::EventData) {
        let value = self.c.dsn_value_input.text().trim().to_string();
        let dsn = &self.args.dsn;
        let st_name = &self.args.setting.name;
        let res = if !value.is_empty() {
            registry::set_dsn_value(dsn.dsn_type, &dsn.name, st_name, &value)
        } else if self.is_database() {
            Err("The path to the database is required, use ':memory:' for an in-memory database".into())
        } else {
            // the driver does not distinguish an empty value from a missing one
            registry::delete_dsn_value(dsn.dsn_type, &dsn.name, st_name)
        };
        match res {
            Ok(_) => {
                self.result = SettingDialogResult::success();
                self.close(nwg::EventData::NoData)
            },
            Err(e) => ui::message_box_error(&format!(
                "Error setting value, DSN: '{}', setting name: '{}', value: '{}', message: '{}'", dsn.name, st_name, value, e))
        }
    }

    pub(super) fn on_delete_button(&mut self, _: nwg::EventData) {
        let dsn = &self.args.dsn;
        let st_name = &self.args.setting.name;
        let confirmed = ui::message_box_warning_yn(&format!(
            "Value: '{}' will be deleted from DSN: '{}'. Would you like to proceed?", st_name, dsn.name));
        if !confirmed {
            return;
        }
        match registry::delete_dsn_value(dsn.dsn_type, &dsn.name, st_name) {
            Ok(_) => {
                self.result = SettingDialogResult::success();
                self.close(nwg::EventData::NoData)
            },
            Err(e) => ui::message_box_error(&format!(
                "Error deleting value, DSN: '{}', setting name: '{}', message: '{}'", dsn.name, st_name, e))
        }
    }

    pub(super) fn on_bool_value_change(&mut self, _: nwg::EventData) {
        let checked = self.c.bool_value_checkbox.check_state() == nwg::CheckBoxState::Checked;
        let value = if checked {
            "true"
        } else {
            "false"
        };
        self.c.dsn_value_input.set_text(&value);
    }

    pub(super) fn on_choose_file(&mut self, _: nwg::EventData) {
        choose_file(&self.c.fs_path_chooser, &self.c.window, &self.c.dsn_value_input);
    }

    pub(super) fn on_enter_key(&mut self, _: nwg::EventData) {
        if self.c.close_button.focus() {
            self.close(nwg::EventData::NoData);
        } else if self.c.delete_button.focus() {
            self.on_delete_button(nwg::EventData::NoData);
        } else if !self.c.fs_path_button.focus() {
            self.on_apply_button(nwg::EventData::NoData);
        }
    }

    fn is_database(&self) -> bool {
        registry::same_name(registry::DATABASE_SETTING_NAME, &self.args.setting.name)
    }

    fn is_file_path(&self) -> bool {
        self.is_database() || registry::same_name(registry::SESSION_INIT_SQL_FILE_SETTING_NAME, &self.args.setting.name)
    }
}

impl ui::PopupDialog<SettingDialogArgs, SettingDialogResult> for SettingDialog {
    fn popup(args: SettingDialogArgs) -> PopupJoinHandle<SettingDialogResult> {
        ui::popup_thread(move || Self::build_ui(Self {
            args,
            ..Default::default()
        }))
    }

    fn init(&mut self) {
        let st = &self.args.setting;
        self.c.name_input.set_text(&st.name);
        self.c.default_value_input.set_text(&st.default_value);
        let dsn_value = self.args.dsn.setting(&st.name).map(|s| s.value.as_str());
        self.c.dsn_value_input.set_text(dsn_value.unwrap_or(""));
        self.c.delete_button.set_enabled(dsn_value.is_some() && !self.is_database());

        // a boolean value is only changed with the checkbox, which shows the value that is in effect
        let is_bool = "BOOLEAN" == st.input_type;
        self.c.dsn_value_input.set_readonly(is_bool);
        self.c.bool_value_checkbox.set_enabled(is_bool);
        if is_bool {
            let checked = is_true(dsn_value.unwrap_or(&st.default_value));
            self.c.bool_value_checkbox.set_check_state(if checked {
                nwg::CheckBoxState::Checked
            } else {
                nwg::CheckBoxState::Unchecked
            });
            if dsn_value.is_none() {
                self.c.dsn_value_input.set_text(if checked { "true" } else { "false" });
            }
        }
        self.c.fs_path_button.set_enabled(self.is_file_path());

        let desc_text = ui::wrap_label_text(&st.description, DESCRIPTION_LINE_CHARS);
        self.c.description_label.set_text(&desc_text);
        let extra_lines = desc_text.lines().count().saturating_sub(DESCRIPTION_LINES) as u32;
        if extra_lines > 0 {
            let (width, height) = self.c.window.size();
            self.c.window.set_size(width, height + extra_lines * DESCRIPTION_LINE_HEIGHT);
        }
        self.result = SettingDialogResult::failure();
        ui::shake_window(&self.c.window);
    }

    fn result(&mut self) -> SettingDialogResult {
        self.result.clone()
    }

    fn close(&mut self, _: nwg::EventData) {
        self.args.notify_parent();
        self.c.window.set_visible(false);
        nwg::stop_thread_dispatch();
    }

    fn on_resize(&mut self, _: EventData) {
        self.c.update_tab_order();
    }
}

/// The values that DuckDB can cast to true
fn is_true(value: &str) -> bool {
    ["true", "t", "yes", "y", "on", "1"].iter().any(|v| v.eq_ignore_ascii_case(value.trim()))
}
