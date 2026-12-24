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

#[derive(Default)]
pub struct AddDsnDialog {
    pub(super) c: AddDsnDialogControls,

    added_dsn: AddDsnDialogResult,
    args: AddDsnDialogArgs,
}

impl AddDsnDialog {

    pub(super) fn on_name_input(&mut self, _: nwg::EventData) {
        self.update_save_button_state();
    }

    pub(super) fn on_choose_db_file(&mut self, _: nwg::EventData) {
        choose_file(&self.c.dbpath_chooser, &self.c.window, &self.c.dbpath_input);
        self.update_save_button_state();
    }

    pub(super) fn on_choose_init_file(&mut self, _: nwg::EventData) {
        choose_file(&self.c.init_chooser, &self.c.window, &self.c.init_input);
    }

    pub(super) fn on_enter_key(&mut self, _: nwg::EventData) {
        if self.c.cancel_button.focus() {
            self.close(nwg::EventData::NoData);
        } else if self.c.save_button.enabled() && !self.c.dbpath_button.focus() && !self.c.init_button.focus() {
            self.on_save_button(nwg::EventData::NoData);
        }
    }

    pub(super) fn on_memory_checkbox_changed(&mut self, _: nwg::EventData) {
        let checked = self.c.use_memory_db_checkbox.check_state() == nwg::CheckBoxState::Checked;
        if checked {
            self.c.dbpath_input.set_text("");
            self.c.dbpath_input.set_readonly(true);
            self.c.dbpath_button.set_enabled(false);
        } else {
            self.c.dbpath_input.set_readonly(false);
            self.c.dbpath_button.set_enabled(true);
        }
        self.update_save_button_state();
    }

    pub(super) fn on_save_button(&mut self, _: nwg::EventData) {
        let name = self.c.name_input.text().trim().to_string();
        if name.is_empty() {
            return;
        }
        let in_memory = self.c.use_memory_db_checkbox.check_state() == nwg::CheckBoxState::Checked;
        let dbpath = if in_memory {
            ":memory:".to_string()
        } else {
            self.c.dbpath_input.text().trim().to_string()
        };
        if dbpath.is_empty() {
            return;
        }
        let session_init_sql_file = self.c.init_input.text().trim().to_string();
        let dsn_type_opt = self.c.dsn_type_combo.selection_string();
        let dsn_type_st = dsn_type_opt.unwrap_or("".to_string());
        if dsn_type_st.is_empty() {
            return;
        }
        let dsn_type = if "System" == dsn_type_st {
            DsnType::SYSTEM
        } else {
            DsnType::USER
        };
        match registry::create_dsn(dsn_type, &name, &dbpath, &session_init_sql_file) {
            Ok(()) => {
                self.added_dsn = AddDsnDialogResult::success(&name, dsn_type);
                self.close(nwg::EventData::NoData)
            },
            Err(e) => ui::message_box_error(&format!(
                "Cannot create Data Source, name: '{}', type: '{}', DB path: '{}', message: '{}'", &name, &dsn_type_st, &dbpath, e))
        }
    }

    fn update_save_button_state(&mut self) {
        let has_name = !self.c.name_input.text().trim().is_empty();
        let has_db = !self.c.dbpath_input.text().trim().is_empty();
        let in_memory = self.c.use_memory_db_checkbox.check_state() == nwg::CheckBoxState::Checked;
        let can_save = has_name && (has_db || in_memory);
        self.c.save_button.set_enabled(can_save);
    }
}

impl ui::PopupDialog<AddDsnDialogArgs, AddDsnDialogResult> for AddDsnDialog {
    fn popup(args: AddDsnDialogArgs) -> ui::PopupJoinHandle<AddDsnDialogResult> {
        ui::popup_thread(move || Self::build_ui(Self {
            args,
            ..Default::default()
        }))
    }

    fn init(&mut self) {
       self.added_dsn = AddDsnDialogResult::cancelled()
    }

    fn result(&mut self) -> AddDsnDialogResult {
        self.added_dsn.clone()
    }

    fn close(&mut self, _: nwg::EventData) {
        self.args.notify_parent();
        self.c.window.set_visible(false);
        nwg::stop_thread_dispatch();
    }

    fn on_resize(&mut self, _: nwg::EventData) {
        self.c.update_tab_order();
    }
}

