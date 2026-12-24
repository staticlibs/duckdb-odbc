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

/// The columns of the view that can be sorted
const SORT_COLUMNS: [SortColumn; 3] = [SortColumn::Name, SortColumn::DsnValue, SortColumn::DefaultValue];

#[derive(Default)]
pub struct AppWindow {
    pub(super) c: AppWindowControls,

    dsns: Vec<RegistryDsn>,
    settings: Vec<DuckDbSetting>,

    sort_order: SortOrder,

    /// The data source to select after the next loading
    next_dsn: Option<(String, DsnType)>,

    about_dialog_join_handle: ui::PopupJoinHandle<()>,
    load_settings_dialog_join_handle: ui::PopupJoinHandle<LoadDsnsDialogResult>,
    setting_dialog_join_handle: ui::PopupJoinHandle<SettingDialogResult>,
    add_dsn_dialog_join_handle: ui::PopupJoinHandle<AddDsnDialogResult>,
}

impl AppWindow {

    pub fn new() -> Self {
        Default::default()
    }

    pub(super) fn init(&mut self) {
        self.c.file_admin_menu_item.set_enabled(!registry::can_change_system_dsns());
        self.open_load_dialog(nwg::EventData::NoData);
    }

    pub(super) fn close(&mut self, _: nwg::EventData) {
        self.c.window.set_visible(false);
        nwg::stop_thread_dispatch();
    }

    pub(super) fn open_about_dialog(&mut self, _: nwg::EventData) {
        self.c.window.set_enabled(false);
        let args = AboutDialogArgs::new(&self.c.about_notice);
        self.about_dialog_join_handle = AboutDialog::popup(args);
    }

    pub(super) fn await_about_dialog(&mut self, _: nwg::EventData) {
        self.c.window.set_enabled(true);
        self.c.about_notice.receive();
        dialog_result(self.about_dialog_join_handle.try_join());
        self.c.filter_input.set_enabled(true);
        self.c.conn_str_input.set_enabled(true);
    }

    pub(super) fn open_load_dialog(&mut self, _: nwg::EventData) {
        if self.next_dsn.is_none() {
            self.next_dsn = self.selected_dsn().map(|d| (d.name.clone(), d.dsn_type));
        }
        self.c.window.set_enabled(false);
        let args = LoadDsnsDialogArgs::new(&self.c.load_settings_notice);
        self.load_settings_dialog_join_handle = LoadDsnsDialog::popup(args);
    }

    pub(super) fn await_load_dialog(&mut self, _: nwg::EventData) {
        self.c.window.set_enabled(true);
        self.c.load_settings_notice.receive();
        let res = dialog_result(self.load_settings_dialog_join_handle.try_join());
        self.dsns = res.dsns;
        self.c.filter_input.set_enabled(true);
        self.c.conn_str_input.set_enabled(true);
        self.reload_dsns_combo();
        self.on_dsn_changed(nwg::EventData::NoData);
    }

    fn selected_dsn(&self) -> Option<&RegistryDsn> {
        self.c.dsn_combo.selection().and_then(|idx| self.dsns.get(idx))
    }

    pub(super) fn on_dsn_changed(&mut self, _: nwg::EventData) {
        let (settings, conn_str) = match self.selected_dsn() {
            Some(dsn) => (settings_list::dsn_settings(dsn), settings_list::connection_string(&dsn.name)),
            None => (settings_list::dsn_settings(&Default::default()), "".to_string())
        };
        self.settings = settings;
        self.c.conn_str_input.set_text(&conn_str);
        self.c.delete_dsn_button.set_enabled(!conn_str.is_empty());
        self.c.copy_conn_str_button.set_enabled(!conn_str.is_empty());
        self.show_settings();
    }

    pub(super) fn on_settings_view_double_click(&mut self, ed: nwg::EventData) {
        if let nwg::EventData::OnListViewItemIndex { row_index, .. } = ed {
            self.open_setting_dialog(row_index);
        }
    }

    pub(super) fn on_enter_key(&mut self, _: nwg::EventData) {
        if self.c.settings_view.focus() {
            if let Some(row_index) = self.c.settings_view.selected_item() {
                self.open_setting_dialog(row_index);
            }
        } else if self.c.filter_input.focus() {
            self.show_settings();
        }
    }

    fn open_setting_dialog(&mut self, row_index: usize) {
        let dsn = match self.selected_dsn() {
            Some(dsn) => dsn.clone(),
            None => return
        };
        let setting = match self.visible_settings().get(row_index) {
            Some(st) => (*st).clone(),
            None => return
        };
        self.c.window.set_enabled(false);
        let args = SettingDialogArgs::new(&self.c.setting_notice, dsn, setting);
        self.setting_dialog_join_handle = SettingDialog::popup(args);
    }

    pub(super) fn await_setting_dialog(&mut self, _: nwg::EventData) {
        self.c.window.set_enabled(true);
        self.c.setting_notice.receive();
        let res = dialog_result(self.setting_dialog_join_handle.try_join());
        self.c.filter_input.set_enabled(true);
        self.c.conn_str_input.set_enabled(true);
        if res.success {
            self.open_load_dialog(nwg::EventData::NoData);
        }
    }

    pub(super) fn open_add_dsn_dialog(&mut self, _: nwg::EventData) {
        self.c.window.set_enabled(false);
        let args = AddDsnDialogArgs::new(&self.c.add_dsn_notice);
        self.add_dsn_dialog_join_handle = AddDsnDialog::popup(args);
    }

    pub(super) fn await_add_dsn_dialog(&mut self, _: nwg::EventData) {
        self.c.window.set_enabled(true);
        self.c.add_dsn_notice.receive();
        let res = dialog_result(self.add_dsn_dialog_join_handle.try_join());
        self.c.filter_input.set_enabled(true);
        self.c.conn_str_input.set_enabled(true);
        if res.added_dsn.is_some() {
            self.next_dsn = res.added_dsn;
            self.open_load_dialog(nwg::EventData::NoData)
        }
    }

    pub(super) fn on_delete_dsn_button(&mut self, _: nwg::EventData) {
        let (name, dsn_type) = match self.selected_dsn() {
            Some(dsn) => (dsn.name.clone(), dsn.dsn_type),
            None => return
        };
        let confirmed = ui::message_box_warning_yn(&format!(
            "{} data source: '{}' will be removed from registry, would you like to proceed?", dsn_type, name));
        if !confirmed {
            return;
        }
        match registry::delete_dsn(dsn_type, &name) {
            Ok(_) => self.open_load_dialog(nwg::EventData::NoData),
            Err(e) => ui::message_box_error(&format!(
                "Error removing data source from registry, type: {}, name: {}, message: {}", dsn_type, name, e))
        }
    }

    pub(super) fn open_website(&mut self, _: nwg::EventData) {
        if let Err(e) = open_url(labels::WEBSITE) {
            ui::message_box_error(&e.to_string());
        }
    }

    pub(super) fn restart_as_administrator(&mut self, _: nwg::EventData) {
        // nothing is started if the user does not agree
        if start_as_administrator().is_ok() {
            self.close(nwg::EventData::NoData);
        }
    }

    pub(super) fn on_settings_view_sort(&mut self, ed: nwg::EventData) {
        let col_idx = if let nwg::EventData::OnListViewItemIndex
                { column_index: col_idx, .. } = ed {
            col_idx
        } else {
           return;
        };
        let column = match SORT_COLUMNS.get(col_idx) {
            Some(column) => *column,
            None => return
        };
        self.sort_order = self.sort_order.click(column);
        self.show_settings();
    }

    pub(super) fn on_filter_changed(&mut self, _: nwg::EventData) {
        self.show_settings()
    }

    pub(super) fn on_copy_conn_str_button(&mut self, _: nwg::EventData) {
        copy_text(&self.c.window, &self.c.conn_str_input.text());
    }

    pub(super) fn on_resize(&mut self, _: nwg::EventData) {
        self.c.update_tab_order();
    }

    fn reload_dsns_combo(&mut self) {
        let next = self.next_dsn.take();
        let idx = next
            .and_then(|(name, dsn_type)| self.dsns.iter()
                .position(|d| d.dsn_type == dsn_type && registry::same_name(&d.name, &name)))
            .unwrap_or(0);
        self.c.dsn_combo.set_collection(settings_list::dsn_labels(&self.dsns));
        if !self.dsns.is_empty() {
            self.c.dsn_combo.set_selection(Some(idx));
        }
    }

    /// The rows of the view
    fn visible_settings(&self) -> Vec<&DuckDbSetting> {
        let filter = self.c.filter_input.text();
        self.settings.iter()
            .filter(|s| settings_list::filter_matches(&filter, &s.name))
            .collect()
    }

    fn show_settings(&mut self) {
        settings_list::sort_settings(&mut self.settings, self.sort_order);
        let sv = &self.c.settings_view;
        for (idx, column) in SORT_COLUMNS.iter().enumerate() {
            let arrow = if *column != self.sort_order.column {
                None
            } else if self.sort_order.ascending {
                Some(nwg::ListViewColumnSortArrow::Up)
            } else {
                Some(nwg::ListViewColumnSortArrow::Down)
            };
            sv.set_column_sort_arrow(idx, arrow);
        }

        sv.set_redraw(false);
        sv.clear();
        for (row_idx, st) in self.visible_settings().iter().enumerate() {
            let texts = [&st.name, &st.dsn_value, &st.default_value, &st.description];
            for (column_idx, text) in texts.iter().enumerate() {
                sv.insert_item(nwg::InsertListViewItem {
                    index: Some(row_idx as i32),
                    column_index: column_idx as i32,
                    text: Some(text.to_string()),
                    image: None
                });
            }
        }
        sv.set_redraw(true);
    }
}

/// The result of a closed dialog. If the dialog has failed, shows the reason and goes on as if it was cancelled.
fn dialog_result<T: Default>(res: Result<T, String>) -> T {
    res.unwrap_or_else(|e| {
        ui::message_box_error(&format!("The dialog has failed, message: {}", e));
        Default::default()
    })
}
