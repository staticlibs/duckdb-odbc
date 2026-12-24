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

use std::path::Path;
use std::ptr;

use winapi::um::shellapi::ShellExecuteW;
use winapi::um::winuser::SW_SHOWNORMAL;

use super::*;

/// The clipboard can be in use by another application
pub fn copy_text(window: &nwg::Window, text: &str) {
    if let Err(e) = nwg::Clipboard::try_set_data_text(window, text) {
        ui::message_box_error(&format!("Cannot copy to clipboard, message: {}", e));
    }
}

pub fn open_url(url: &str) -> Result<(), ConfigError> {
    shell_execute("open", url)
}

/// Starts another instance of this application with administrator rights, Windows asks the user first
pub fn start_as_administrator() -> Result<(), ConfigError> {
    let exe = std::env::current_exe()?;
    shell_execute("runas", &exe.to_string_lossy())
}

fn shell_execute(verb: &str, target: &str) -> Result<(), ConfigError> {
    let to_wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb_wide, target_wide) = (to_wide(verb), to_wide(target));
    let res = unsafe {
        ShellExecuteW(ptr::null_mut(), verb_wide.as_ptr(), target_wide.as_ptr(),
            ptr::null(), ptr::null(), SW_SHOWNORMAL)
    };
    // the function reports errors as small values, for historical reasons
    if res as usize > 32 {
        Ok(())
    } else {
        Err(ConfigError::from_string(format!("Cannot open '{}', message: {}", target, std::io::Error::last_os_error())))
    }
}

/// The directory where a file chooser starts: the one of the current file, or the current directory
pub fn chooser_directory(file: &str) -> Option<String> {
    Path::new(file.trim()).parent()
        .filter(|dir| dir.is_absolute() && dir.is_dir())
        .map(|dir| dir.to_path_buf())
        .or_else(|| std::env::current_dir().ok())
        .and_then(|dir| dir.to_str().map(|s| s.to_string()))
}

/// Lets the user choose a file and writes its path to the input
pub fn choose_file(chooser: &nwg::FileDialog, window: &nwg::Window, input: &nwg::TextInput) {
    if let Some(dir) = chooser_directory(&input.text()) {
        let _ = chooser.set_default_folder(&dir);
    }
    if chooser.run(Some(window)) {
        if let Ok(file) = chooser.get_selected_item() {
            input.set_text(&file.to_string_lossy());
        }
    }
}
