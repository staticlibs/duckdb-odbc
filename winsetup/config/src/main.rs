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

#![windows_subsystem = "windows"]

mod common;
mod about_dialog;
mod add_dsn_dialog;
mod app_window;
mod load_dsns_dialog;
mod setting_dialog;
#[cfg(test)]
mod gui_test;

use nwg::NativeUi;

fn main() {
    show_panics();
    run();
}

fn run() {
    nwg::init().expect("Failed to init Native Windows GUI");
    nwg::Font::set_global_family("Segoe UI").expect("Failed to set default font");

    let data = app_window::AppWindow::new();
    let _app = app_window::AppWindow::build_ui(data).expect("Failed to build UI");

    nwg::dispatch_thread_events();
}

/// The application has no console, without this it would disappear without a message.
/// Failures of the dialogs, which have their own threads, are shown by the main window.
fn show_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default_hook(info);
        if Some("main") == std::thread::current().name() {
            nwg_ui::message_box_error(&format!("The application has failed and will be closed.\n\n{}", info));
        }
    }));
}
