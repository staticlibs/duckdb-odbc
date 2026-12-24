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

/// The dialog does not only flash on the screen
const MIN_VISIBLE_MS: i64 = 300;

#[derive(Default)]
pub struct LoadDsnsDialog {
    pub(super) c: LoadDsnsDialogControls,

    loaded_dsns: LoadDsnsDialogResult,
    args: LoadDsnsDialogArgs,
    load_join_handle: ui::PopupJoinHandle<LoadDsnsResult>,
}

impl LoadDsnsDialog {
    pub fn on_load_complete(&mut self, _: nwg::EventData) {
        self.c.load_notice.receive();
        let res = self.load_join_handle.try_join().unwrap_or_else(LoadDsnsResult::failure);
        self.stop_progress_bar(res.success);
        if res.success {
            self.loaded_dsns = LoadDsnsDialogResult::new(res.dsns);
            self.close(nwg::EventData::NoData);
            return;
        }
        self.c.label.set_text("Load settings failed");
        self.c.details_box.set_text(&res.message);
        self.c.copy_clipboard_button.set_enabled(true);
        self.c.close_button.set_enabled(true);
    }

    /// Closing the dialog while it loads would leave the main window without data sources
    pub fn on_close_request(&mut self, data: nwg::EventData) {
        if self.c.close_button.enabled() {
            self.close(nwg::EventData::NoData);
        } else if let nwg::EventData::OnWindowClose(close_data) = data {
            close_data.close(false);
        }
    }

    pub fn copy_to_clipboard(&mut self, _: nwg::EventData) {
        copy_text(&self.c.window, &self.c.details_box.text());
    }

    pub fn stop_progress_bar(&self, success: bool) {
        self.c.progress_bar.set_marquee(false, 0);
        self.c.progress_bar.remove_flags(nwg::ProgressBarFlags::MARQUEE);
        self.c.progress_bar.set_pos(1);
        if !success {
            self.c.progress_bar.set_state(nwg::ProgressBarState::Error)
        }
    }
}

impl ui::PopupDialog<LoadDsnsDialogArgs, LoadDsnsDialogResult> for LoadDsnsDialog {
    fn popup(args: LoadDsnsDialogArgs) -> ui::PopupJoinHandle<LoadDsnsDialogResult> {
        ui::popup_thread(move || Self::build_ui(Self {
            args,
            ..Default::default()
        }))
    }

    fn init(&mut self) {
        let sender = self.c.load_notice.popup_sender();
        let join_handle = thread::spawn(move || {
            let start = Instant::now();
            let res = match registry::list_duckdb_dsns() {
                Ok(dsns) => LoadDsnsResult::success(dsns),
                Err(e) => LoadDsnsResult::failure(format!("{}", e))
            };
            let remaining = MIN_VISIBLE_MS - start.elapsed().as_millis() as i64;
            if remaining > 0 {
                thread::sleep(Duration::from_millis(remaining as u64));
            }
            sender.send();
            res
        });
        self.load_join_handle = ui::PopupJoinHandle::from(join_handle);
    }

    fn result(&mut self) -> LoadDsnsDialogResult {
        self.loaded_dsns.clone()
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

