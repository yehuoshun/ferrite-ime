#![allow(unsafe_code, non_snake_case)]

use std::cell::RefCell;
use std::ffi::c_void;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, ERROR_SUCCESS, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, DrawTextW, FillRect, FrameRect, SelectObject, SetBkMode,
    SetTextColor, BACKGROUND_MODE, DT_CENTER, DT_SINGLELINE, DT_VCENTER, HDC,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use ferrite_tsf_host::Rect as LayoutRect;

use super::WindowState;

pub(super) fn work_area() -> LayoutRect {
    let mut rect = RECT::default();
    // SAFETY: rect is a valid out pointer for SPI_GETWORKAREA.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() && rect.right > rect.left && rect.bottom > rect.top {
        LayoutRect::new(rect.left, rect.top, rect.right, rect.bottom)
    } else {
        LayoutRect::new(0, 0, 1920, 1080)
    }
}

pub(super) fn system_prefers_dark() -> bool {
    let mut value: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: value and size are valid out pointers for a DWORD query.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && value == 0
}

pub fn cursor_anchor() -> Option<LayoutRect> {
    let mut point = POINT::default();
    // SAFETY: point is a valid out pointer.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some(LayoutRect::new(point.x, point.y, point.x + 1, point.y + 1))
}

pub(super) fn client_point(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xffff) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
    (x, y)
}

pub(super) unsafe fn paint_window(hdc: HDC, state: &RefCell<WindowState>) {
    let state = state.borrow();
    let Some(layout) = state.layout.as_ref() else {
        return;
    };
    let bounds = layout.bounds;
    let client = RECT {
        left: 0,
        top: 0,
        right: bounds.width(),
        bottom: bounds.height(),
    };
    let background = CreateSolidBrush(COLORREF(state.theme.background));
    FillRect(hdc, &client, background);
    let _ = DeleteObject(background);
    let old_font = SelectObject(hdc, state.font);
    let _ = SetBkMode(hdc, BACKGROUND_MODE(1));
    for (index, candidate) in state.participants.iter().enumerate() {
        let Some(rect) = layout.items.get(index) else {
            break;
        };
        let local = RECT {
            left: rect.left - bounds.left,
            top: rect.top - bounds.top,
            right: rect.right - bounds.left,
            bottom: rect.bottom - bounds.top,
        };
        if state.hover.unwrap_or(state.highlighted) == index {
            let highlight = CreateSolidBrush(COLORREF(state.theme.highlight_background));
            FillRect(hdc, &local, highlight);
            let _ = DeleteObject(highlight);
            let _ = SetTextColor(hdc, COLORREF(state.theme.highlight_foreground));
        } else {
            let _ = SetTextColor(hdc, COLORREF(state.theme.foreground));
        }
        let mut text: Vec<u16> = candidate.text.encode_utf16().collect();
        let mut rect = local;
        DrawTextW(
            hdc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    if state.page_count > 1 {
        let page_rect = layout.page;
        let local = RECT {
            left: page_rect.left - bounds.left,
            top: page_rect.top - bounds.top,
            right: page_rect.right - bounds.left,
            bottom: page_rect.bottom - bounds.top,
        };
        let _ = SetTextColor(hdc, COLORREF(state.theme.foreground));
        let mut label: Vec<u16> = format!("{}/{}", state.page, state.page_count)
            .encode_utf16()
            .collect();
        let mut rect = local;
        DrawTextW(
            hdc,
            &mut label,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    let border = CreateSolidBrush(COLORREF(state.theme.border));
    FrameRect(hdc, &client, border);
    let _ = DeleteObject(border);
    SelectObject(hdc, old_font);
}
