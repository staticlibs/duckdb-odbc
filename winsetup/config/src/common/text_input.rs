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

use std::mem;
use std::ptr;

use winapi::shared::minwindef::LPARAM;
use winapi::shared::minwindef::WPARAM;
use winapi::shared::windef::HDC;
use winapi::shared::windef::HWND;
use winapi::shared::windef::POINT;
use winapi::shared::windef::RECT;
use winapi::um::commctrl::DefSubclassProc;
use winapi::um::wingdi;
use winapi::um::winuser;

/// Smaller values are reserved by NWG
const HANDLER_ID: usize = 0x10001;

/// The border of the edit control
const BORDER: i32 = 1;
/// The edit control leaves this space between its edge and the text, but only if there is enough of it on both sides
const PADDING: i32 = 2;

const EM_SETREADONLY: u32 = winuser::EM_SETREADONLY as u32;

/// The edit control always draws the text at the top of its client area, so the area is made only as high as necessary
/// and is put into the middle of the control. NWG does this too, but its result is a few pixels too high.
///
/// The control draws the border at the edges of the client area, so its top and bottom lines are moved to the edges of
/// the window here.
///
/// Has to be called after the font is set and before the layout is built.
pub fn center_text(inputs: &[&nwg::TextInput]) -> Result<(), nwg::NwgError> {
    for input in inputs {
        // the handler is removed together with the window
        nwg::bind_raw_event_handler(&input.handle, HANDLER_ID, |hwnd, msg, w, l| unsafe {
            handle_message(hwnd, msg, w, l)
        })?;
    }
    Ok(())
}

unsafe fn handle_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
    match msg {
        winuser::WM_NCCALCSIZE => {
            // the first field of NCCALCSIZE_PARAMS is a rectangle too
            let rect = &mut *(l as *mut RECT);
            let margin = (rect.bottom - rect.top - text_height(hwnd)) / 2 - PADDING;
            if margin > 0 {
                winuser::InflateRect(rect, 0, -margin);
            }
            Some(0)
        },
        // the margins behave like the rest of the control
        winuser::WM_NCHITTEST => Some(winuser::HTCLIENT),
        winuser::WM_NCPAINT => {
            let res = DefSubclassProc(hwnd, msg, w, l);
            let dc = winuser::GetWindowDC(hwnd);
            paint_margins(hwnd, dc);
            winuser::ReleaseDC(hwnd, dc);
            Some(res)
        },
        winuser::WM_PAINT => {
            let res = DefSubclassProc(hwnd, msg, w, l);
            let dc = winuser::GetDC(hwnd);
            clear_inner_lines(hwnd, dc);
            winuser::ReleaseDC(hwnd, dc);
            Some(res)
        },
        winuser::WM_PRINT => {
            let res = DefSubclassProc(hwnd, msg, w, l);
            if l & winuser::PRF_NONCLIENT as LPARAM != 0 {
                paint_margins(hwnd, w as HDC);
            }
            Some(res)
        },
        winuser::WM_PRINTCLIENT => {
            let res = DefSubclassProc(hwnd, msg, w, l);
            clear_inner_lines(hwnd, w as HDC);
            Some(res)
        },
        // the background is changed
        winuser::WM_ENABLE | EM_SETREADONLY => {
            let res = DefSubclassProc(hwnd, msg, w, l);
            winuser::RedrawWindow(hwnd, ptr::null(), ptr::null_mut(), winuser::RDW_FRAME | winuser::RDW_INVALIDATE);
            Some(res)
        },
        _ => None
    }
}

unsafe fn text_height(hwnd: HWND) -> i32 {
    let font = winuser::SendMessageW(hwnd, winuser::WM_GETFONT, 0, 0);
    let dc = winuser::GetDC(hwnd);
    let old = wingdi::SelectObject(dc, font as _);
    let mut metrics: wingdi::TEXTMETRICW = mem::zeroed();
    wingdi::GetTextMetricsW(dc, &mut metrics);
    wingdi::SelectObject(dc, old);
    winuser::ReleaseDC(hwnd, dc);
    metrics.tmHeight
}

/// The client area relative to the window, and the size of the window
unsafe fn areas(hwnd: HWND) -> (RECT, i32, i32) {
    let mut window: RECT = mem::zeroed();
    winuser::GetWindowRect(hwnd, &mut window);
    let mut client: RECT = mem::zeroed();
    winuser::GetClientRect(hwnd, &mut client);
    let mut origin = POINT { x: 0, y: 0 };
    winuser::ClientToScreen(hwnd, &mut origin);
    winuser::OffsetRect(&mut client, origin.x - window.left, origin.y - window.top);
    (client, window.right - window.left, window.bottom - window.top)
}

unsafe fn fill(dc: HDC, color: i32, left: i32, top: i32, right: i32, bottom: i32) {
    winuser::FillRect(dc, &RECT { left, top, right, bottom }, winuser::GetSysColorBrush(color));
}

unsafe fn background(hwnd: HWND) -> i32 {
    let style = winuser::GetWindowLongW(hwnd, winuser::GWL_STYLE) as u32;
    if winuser::IsWindowEnabled(hwnd) == 0 || style & winuser::ES_READONLY != 0 {
        winuser::COLOR_BTNFACE
    } else {
        winuser::COLOR_WINDOW
    }
}

/// The space above and below the client area, with the border. The coordinates are relative to the window.
unsafe fn paint_margins(hwnd: HWND, dc: HDC) {
    let (client, width, height) = areas(hwnd);
    if client.top == 0 {
        return;
    }
    let color = background(hwnd);
    fill(dc, winuser::COLOR_WINDOWFRAME, 0, 0, width, client.top);
    fill(dc, color, BORDER, BORDER, width - BORDER, client.top);
    fill(dc, winuser::COLOR_WINDOWFRAME, 0, client.bottom, width, height);
    fill(dc, color, BORDER, client.bottom, width - BORDER, height - BORDER);
}

/// The top and bottom lines of the border that the edit control draws. The coordinates are relative to the client area.
unsafe fn clear_inner_lines(hwnd: HWND, dc: HDC) {
    let (client, width, _) = areas(hwnd);
    if client.top == 0 {
        return;
    }
    let (color, height) = (background(hwnd), client.bottom - client.top);
    fill(dc, color, BORDER, 0, width - BORDER, BORDER);
    fill(dc, color, BORDER, height - BORDER, width - BORDER, height);
}
