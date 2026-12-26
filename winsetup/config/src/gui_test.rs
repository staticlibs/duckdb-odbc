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

//! Runs the application like a user would. The registry of the test is used, see `registry::tests`.
//!
//! No visible desktop is needed. If `GUI_TEST_PICTURES` is set, pictures of the windows are saved to this directory.

use std::env;
use std::fs;
use std::mem;
use std::path::PathBuf;
use std::ptr;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use winapi::shared::minwindef::LPARAM;
use winapi::shared::minwindef::WPARAM;
use winapi::shared::windef;
use winapi::shared::windef::HDC;
use winapi::shared::windef::HWND;
use winapi::um::commctrl;
use winapi::um::wingdi;
use winapi::um::winuser;

use super::*;
use common::registry;
use common::registry::tests::TestRegistry;
use common::DsnType;

const MAIN: &str = "DuckDB ODBC Configuration";
const SETTING: &str = "Change Setting";
const ADD: &str = "Add Data Source";

#[derive(Clone, Copy)]
struct Win(HWND);

impl Win {
    fn send(self, msg: u32, w: WPARAM, l: LPARAM) -> isize {
        unsafe { winuser::SendMessageW(self.0, msg, w, l) }
    }

    fn post(self, msg: u32, w: WPARAM, l: LPARAM) {
        unsafe { winuser::PostMessageW(self.0, msg, w, l) };
    }

    fn text(self) -> String {
        let mut buf = vec![0u16; 4096];
        let len = self.send(winuser::WM_GETTEXT, buf.len(), buf.as_mut_ptr() as LPARAM) as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    fn set_text(self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        self.send(winuser::WM_SETTEXT, 0, wide.as_ptr() as LPARAM);
    }

    fn class(self) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { winuser::GetClassNameW(self.0, buf.as_mut_ptr(), buf.len() as i32) } as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    fn enabled(self) -> bool {
        unsafe { winuser::IsWindowEnabled(self.0) != 0 }
    }

    /// `IsWindowVisible` is always false on a hidden desktop
    fn visible(self) -> bool {
        unsafe { winuser::GetWindowLongW(self.0, winuser::GWL_STYLE) as u32 & winuser::WS_VISIBLE != 0 }
    }

    fn children(self) -> Vec<Win> {
        unsafe extern "system" fn add(hwnd: HWND, res: LPARAM) -> i32 {
            (*(res as *mut Vec<Win>)).push(Win(hwnd));
            1
        }
        let mut res: Vec<Win> = vec!();
        unsafe { winuser::EnumChildWindows(self.0, Some(add), &mut res as *mut _ as LPARAM) };
        res
    }

    /// The controls of a class, from top to bottom and from left to right
    fn controls(self, class: &str) -> Vec<Win> {
        let position = |w: &Win| unsafe {
            let mut rect = mem::zeroed();
            winuser::GetWindowRect(w.0, &mut rect);
            // controls of a row can have small differences
            (rect.top / 10, rect.left)
        };
        let mut res: Vec<Win> = self.children().into_iter()
            .filter(|w| w.class().eq_ignore_ascii_case(class) && w.0 != self.0)
            .collect();
        res.sort_by_key(position);
        res
    }

    fn button(self, text: &str) -> Win {
        *self.controls("Button").iter().find(|b| b.text() == text)
            .unwrap_or_else(|| panic!("No button '{}' in '{}'", text, self.text()))
    }

    fn click(self, button: &str) {
        let button = self.button(button);
        assert!(button.enabled(), "Disabled: {}", button.text());
        let id = unsafe { winuser::GetDlgCtrlID(button.0) } as WPARAM & 0xffff;
        self.post(winuser::WM_COMMAND, id, button.0 as LPARAM);
    }

    fn check(self, button: &str, checked: bool) {
        self.button(button).send(winuser::BM_SETCHECK, checked as WPARAM, 0);
        self.click(button);
    }

    fn press(self, key: i32) {
        self.post(winuser::WM_COMMAND, key as WPARAM, 0);
    }
}

fn windows() -> Vec<Win> {
    Win(unsafe { winuser::GetDesktopWindow() }).children().into_iter()
        .filter(|w| {
            let mut pid = 0;
            unsafe { winuser::GetWindowThreadProcessId(w.0, &mut pid) };
            pid == std::process::id() && unsafe { winuser::GetParent(w.0) }.is_null() | ("#32770" == w.class())
        })
        .collect()
}

fn wait<T, F: FnMut() -> Option<T>>(what: &str, mut f: F) -> T {
    let start = Instant::now();
    loop {
        if let Some(res) = f() {
            return res;
        }
        if start.elapsed() > Duration::from_secs(10) {
            let open: Vec<String> = windows().iter().filter(|w| w.visible()).map(|w| w.text()).collect();
            panic!("No {}, open windows: {:?}", what, open);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_window(title: &str) -> Win {
    wait(title, || windows().into_iter().find(|w| w.visible() && w.enabled() && w.text().starts_with(title)))
}

fn wait_closed(title: &str) {
    wait(&format!("end of {}", title), || {
        if windows().iter().any(|w| w.visible() && w.text().starts_with(title)) { None } else { Some(()) }
    })
}

/// Waits until the main window can be used and has the expected rows
fn wait_rows(main: Win, rows: isize) {
    let view = main.controls("SysListView32")[0];
    wait(&format!("{} rows", rows), || {
        if main.enabled() && rows == view.send(commctrl::LVM_GETITEMCOUNT, 0, 0) { Some(()) } else { None }
    })
}

fn cell(main: Win, row: i32, column: i32) -> String {
    let mut buf = vec![0u16; 1024];
    let mut item: commctrl::LVITEMW = unsafe { mem::zeroed() };
    item.iSubItem = column;
    item.cchTextMax = buf.len() as i32;
    item.pszText = buf.as_mut_ptr();
    let len = main.controls("SysListView32")[0]
        .send(commctrl::LVM_GETITEMTEXTW, row as WPARAM, &mut item as *mut _ as LPARAM) as usize;
    String::from_utf16_lossy(&buf[..len])
}

/// Leaves only this setting in the list and opens it
fn open_setting(main: Win, name: &str) -> Win {
    main.controls("Edit")[0].set_text(name);
    wait_rows(main, 1);
    assert_eq!(cell(main, 0, 0), name);
    let view = main.controls("SysListView32")[0];
    let mut data: commctrl::NMITEMACTIVATE = unsafe { mem::zeroed() };
    data.hdr.hwndFrom = view.0;
    data.hdr.idFrom = unsafe { winuser::GetDlgCtrlID(view.0) } as usize;
    data.hdr.code = commctrl::NM_DBLCLK;
    main.send(winuser::WM_NOTIFY, data.hdr.idFrom, &data as *const _ as LPARAM);
    let dialog = wait_window(SETTING);
    assert!(!main.enabled());
    dialog
}

fn selected_dsn(main: Win) -> String {
    main.controls("ComboBox")[0].text()
}

fn user_dsn_value(dsn: &str, name: &str) -> Option<String> {
    registry::list_duckdb_dsns().unwrap().iter()
        .find(|d| d.name == dsn && DsnType::USER == d.dsn_type)
        .and_then(|d| d.setting(name).map(|s| s.value.clone()))
}

/// The space above and below the text is the same in all text fields
fn assert_text_is_centered(window: Win) {
    for edit in window.controls("Edit") {
        let (above, below) = unsafe {
            let mut rect = mem::zeroed();
            winuser::GetWindowRect(edit.0, &mut rect);
            let mut text: windef::RECT = mem::zeroed();
            edit.send(winuser::EM_GETRECT as u32, 0, &mut text as *mut _ as LPARAM);
            let mut top = windef::POINT { x: 0, y: text.top };
            winuser::ClientToScreen(edit.0, &mut top);
            let dc = winuser::GetDC(edit.0);
            wingdi::SelectObject(dc, edit.send(winuser::WM_GETFONT, 0, 0) as _);
            let mut metrics = mem::zeroed();
            wingdi::GetTextMetricsW(dc, &mut metrics);
            winuser::ReleaseDC(edit.0, dc);
            (top.y - rect.top, rect.bottom - top.y - metrics.tmHeight)
        };
        assert!(above > 0 && (above - below).abs() <= 1, "above: {}, below: {}, text: {:?}", above, below, edit.text());
    }
}

fn picture(window: Win, name: &str) {
    assert_text_is_centered(window);
    let dir = match env::var_os("GUI_TEST_PICTURES") {
        Some(dir) => PathBuf::from(dir),
        None => return
    };
    // the text of the controls is painted after the window is shown
    thread::sleep(Duration::from_millis(200));
    let mut header: wingdi::BITMAPINFO = unsafe { mem::zeroed() };
    let pixels = unsafe {
        let mut rect = mem::zeroed();
        winuser::GetWindowRect(window.0, &mut rect);
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        header.bmiHeader.biSize = mem::size_of::<wingdi::BITMAPINFOHEADER>() as u32;
        header.bmiHeader.biWidth = width;
        header.bmiHeader.biHeight = height;
        header.bmiHeader.biPlanes = 1;
        header.bmiHeader.biBitCount = 32;
        let dc: HDC = wingdi::CreateCompatibleDC(ptr::null_mut());
        let mut bits = ptr::null_mut();
        let bitmap = wingdi::CreateDIBSection(dc, &header, wingdi::DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        let old = wingdi::SelectObject(dc, bitmap as _);
        let flags = winuser::PRF_NONCLIENT | winuser::PRF_CLIENT | winuser::PRF_CHILDREN | winuser::PRF_ERASEBKGND;
        window.send(winuser::WM_PRINT, dc as WPARAM, flags as LPARAM);
        let pixels = std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).to_vec();
        wingdi::SelectObject(dc, old);
        wingdi::DeleteObject(bitmap as _);
        wingdi::DeleteDC(dc);
        pixels
    };
    let mut file = vec!();
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&54u32.to_le_bytes());
    file.extend_from_slice(unsafe {
        std::slice::from_raw_parts(&header.bmiHeader as *const _ as *const u8, 40)
    });
    file.extend_from_slice(&pixels);
    fs::write(dir.join(format!("{}.bmp", name)), file).unwrap();
}

#[test]
fn gui_changes_data_sources() {
    let _registry = TestRegistry::new();
    registry::create_dsn(DsnType::USER, "one", "C:\\one.db", "").unwrap();
    registry::create_dsn(DsnType::SYSTEM, "one", ":memory:", "").unwrap();
    let all_rows = common::all_settings().len() as isize + 2;

    let app = thread::spawn(run);
    let main = wait_window(MAIN);
    wait_rows(main, all_rows);
    let combo = main.controls("ComboBox")[0];
    assert_eq!(selected_dsn(main), "one (System)");
    assert_eq!((cell(main, 0, 0), cell(main, 0, 1)), ("database".to_string(), ":memory:".to_string()));
    picture(main, "main");

    // the other data source with the same name
    combo.send(winuser::CB_SETCURSEL, 1, 0);
    let combo_id = unsafe { winuser::GetDlgCtrlID(combo.0) } as WPARAM & 0xffff;
    main.send(winuser::WM_COMMAND, combo_id | (winuser::CBN_SELCHANGE as WPARAM) << 16, combo.0 as LPARAM);
    assert_eq!(cell(main, 0, 1), "C:\\one.db");

    // text value
    let dialog = open_setting(main, "worker_threads");
    dialog.controls("Edit")[2].set_text("4");
    picture(dialog, "setting");
    dialog.click("Apply value");
    wait_closed(SETTING);
    wait_rows(main, 1);
    assert_eq!(selected_dsn(main), "one (User)");
    assert_eq!(cell(main, 0, 1), "4");
    assert_eq!(user_dsn_value("one", "worker_threads").unwrap(), "4");

    // boolean value
    let dialog = open_setting(main, "preserve_insertion_order");
    let checked = dialog.button("Set value ON/OFF").send(winuser::BM_GETCHECK, 0, 0);
    assert_eq!(checked, winuser::BST_CHECKED as isize);
    dialog.check("Set value ON/OFF", false);
    wait("text of the check box", || if "false" == dialog.controls("Edit")[2].text() { Some(()) } else { None });
    dialog.press(winuser::IDOK);
    wait_closed(SETTING);
    wait_rows(main, 1);
    assert_eq!(user_dsn_value("one", "preserve_insertion_order").unwrap(), "false");

    // delete, with a question
    let dialog = open_setting(main, "worker_threads");
    dialog.click("Delete");
    wait_window("Warning").press(winuser::IDYES);
    wait_closed(SETTING);
    wait_rows(main, 1);
    assert_eq!(user_dsn_value("one", "worker_threads"), None);

    // cancel, with the longest description
    let longest = common::all_settings().into_iter().max_by_key(|s| s.description.len()).unwrap();
    let dialog = open_setting(main, &longest.name);
    picture(dialog, "setting_long");
    dialog.press(winuser::IDCANCEL);
    wait_closed(SETTING);
    wait_rows(main, 1);

    // file path
    let dialog = open_setting(main, "session_init_sql_file");
    assert!(dialog.button("Choose").enabled());
    assert!(!dialog.button("Delete").enabled());
    dialog.click("Cancel");
    wait_closed(SETTING);
    main.controls("Edit")[0].set_text("");
    wait_rows(main, all_rows);

    // a wrong name, then a correct one
    main.click("Add DSN");
    let dialog = wait_window(ADD);
    assert!(!dialog.button("Save").enabled());
    dialog.controls("Edit")[0].set_text("two;");
    dialog.check("Use in-memory database", true);
    wait("enabled button", || if dialog.button("Save").enabled() { Some(()) } else { None });
    dialog.click("Save");
    let error = wait_window("Error");
    assert!(!dialog.enabled());
    error.press(winuser::IDCANCEL);
    wait_closed("Error");
    dialog.controls("Edit")[0].set_text(" two ");
    picture(dialog, "add");
    dialog.click("Save");
    wait_closed(ADD);
    wait("new data source", || if main.enabled() && "two" == selected_dsn(main) { Some(()) } else { None });
    assert_eq!(user_dsn_value("two", "database").unwrap(), ":memory:");

    main.click("Remove DSN");
    wait_window("Warning").press(winuser::IDYES);
    wait("removal", || if main.enabled() && "one (System)" == selected_dsn(main) { Some(()) } else { None });
    assert_eq!(user_dsn_value("two", "database"), None);

    // the first item of the second menu
    let about = unsafe {
        let menu = winuser::GetSubMenu(winuser::GetMenu(main.0), 1);
        (0, menu)
    };
    main.post(winuser::WM_MENUCOMMAND, about.0, about.1 as LPARAM);
    let dialog = wait_window("About");
    picture(dialog, "about");
    dialog.press(winuser::IDCANCEL);
    wait_closed("About");

    wait("enabled window", || if main.enabled() { Some(()) } else { None });
    main.post(winuser::WM_CLOSE, 0, 0);
    app.join().unwrap();
}
