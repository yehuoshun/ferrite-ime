#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! Native, non-activating GDI candidate window owned by the TSF text service.

use std::cell::RefCell;
use std::rc::Rc;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassExW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA,
    HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use ferrite_config::Theme;
use ferrite_tsf::CandidateItem;
use ferrite_tsf_host::{CandidateWindowLayout, CandidateWindowMetrics, CandidateWindowTheme, Rect};

mod paint;
mod presenter;
pub use paint::cursor_anchor;
pub use presenter::{anchor_for_range, WindowPresenter};

pub type ClickHandler = Rc<RefCell<Option<Box<dyn FnMut(u8)>>>>;

struct WindowState {
    font: windows::Win32::Graphics::Gdi::HFONT,
    theme: CandidateWindowTheme,
    participants: Vec<CandidateItem>,
    page: usize,
    page_count: usize,
    highlighted: usize,
    layout: Option<CandidateWindowLayout>,
    hover: Option<usize>,
    click_handler: ClickHandler,
}

impl Drop for WindowState {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(self.font);
        }
    }
}

/// Owns one top-level candidate window; dropping it destroys the window.
pub struct CandidateWindow {
    hwnd: HWND,
    state: Rc<RefCell<WindowState>>,
}

impl CandidateWindow {
    /// Create a hidden candidate window. Returns `None` when Win32 window creation fails.
    pub fn new(theme: Theme, click_handler: ClickHandler) -> Option<Self> {
        let hinstance = unsafe { GetModuleHandleW(PCWSTR::null()).ok()? };
        let class = w!("FerriteImeCandidateWindow");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: HINSTANCE(hinstance.0),
            hIcon: Default::default(),
            hCursor: Default::default(),
            hbrBackground: Default::default(),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class,
            hIconSm: Default::default(),
        };
        // SAFETY: `wc` is fully initialized and lives for the call.
        unsafe {
            RegisterClassExW(&wc);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class,
                w!("Ferrite 输入法"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                HWND::default(),
                None::<&windows::Win32::UI::WindowsAndMessaging::HMENU>,
                HINSTANCE(hinstance.0),
                None,
            )
            .ok()?
        };
        let resolved = CandidateWindowTheme::for_theme(theme, paint::system_prefers_dark());
        let font = unsafe {
            windows::Win32::Graphics::Gdi::CreateFontW(
                -16,
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                w!("Microsoft YaHei"),
            )
        };
        let state = Rc::new(RefCell::new(WindowState {
            font,
            theme: resolved,
            participants: Vec::new(),
            page: 1,
            page_count: 1,
            highlighted: 0,
            layout: None,
            hover: None,
            click_handler,
        }));
        // SAFETY: state pointer stays valid until DestroyWindow in Drop.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&state) as isize);
        }
        Some(Self { hwnd, state })
    }

    /// Update contents and position from trusted measured widths; shows the window.
    pub fn update(
        &mut self,
        candidates: &[CandidateItem],
        page: usize,
        page_count: usize,
        anchor: Rect,
        highlighted: usize,
    ) {
        let work_area = paint::work_area();
        let mut state = self.state.borrow_mut();
        let hdc = unsafe { windows::Win32::Graphics::Gdi::GetDC(self.hwnd) };
        let old = unsafe { windows::Win32::Graphics::Gdi::SelectObject(hdc, state.font) };
        let mut widths = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            let utf16: Vec<u16> = candidate.text.encode_utf16().collect();
            let mut size = SIZE::default();
            // SAFETY: utf16 buffer and size pointer are valid for the call.
            let ok = unsafe {
                windows::Win32::Graphics::Gdi::GetTextExtentPoint32W(hdc, &utf16, &mut size)
            };
            widths.push(if ok.as_bool() { size.cx + 24 } else { 48 });
        }
        let page_label = format!("{page}/{page_count}");
        let page_utf16: Vec<u16> = if page_count > 1 {
            page_label.encode_utf16().collect()
        } else {
            Vec::new()
        };
        let mut page_size = SIZE::default();
        let page_width = if page_utf16.is_empty() {
            0
        } else {
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::GetTextExtentPoint32W(
                    hdc,
                    &page_utf16,
                    &mut page_size,
                );
            };
            page_size.cx + 8
        };
        unsafe {
            windows::Win32::Graphics::Gdi::SelectObject(hdc, old);
            windows::Win32::Graphics::Gdi::ReleaseDC(self.hwnd, hdc);
        }
        let metrics = CandidateWindowMetrics::default();
        let layout = CandidateWindowLayout::compute(
            anchor, work_area, &widths, page_width, page_count, &metrics,
        );
        let bounds = layout.bounds;
        state.participants = candidates.to_vec();
        state.page = page;
        state.page_count = page_count;
        state.highlighted = highlighted.min(candidates.len().saturating_sub(1));
        state.layout = Some(layout);
        state.hover = None;
        drop(state);
        // SAFETY: hwnd is valid while self is alive; flags avoid activation and steal.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    pub fn hide(&mut self) {
        let mut state = self.state.borrow_mut();
        state.layout = None;
        state.participants.clear();
        state.highlighted = 0;
        state.hover = None;
        drop(state);
        // SAFETY: hwnd is valid while self is alive.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        // Clear user data first so no late message can observe a dead Rc.
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe fn with_state<R>(hwnd: HWND, f: impl FnOnce(&RefCell<WindowState>) -> R) -> Option<R> {
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<WindowState>;
    if raw.is_null() {
        return None;
    }
    Some(f(&*raw))
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            let mut paint_struct = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut paint_struct);
            let _ = with_state(hwnd, |state| paint::paint_window(hdc, state));
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &paint_struct);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = paint::client_point(lparam);
            let changed = with_state(hwnd, |state| {
                let mut state = state.borrow_mut();
                let hover = state.layout.as_ref().and_then(|layout| {
                    layout.hit_test(layout.bounds.left + x, layout.bounds.top + y)
                });
                if state.hover != hover {
                    state.hover = hover;
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = paint::client_point(lparam);
            let handler = with_state(hwnd, |state| {
                let state = state.borrow();
                let layout = state.layout.as_ref()?;
                let index = layout.hit_test(layout.bounds.left + x, layout.bounds.top + y)?;
                let candidate = state.participants.get(index)?.clone();
                Some((candidate.index, Rc::clone(&state.click_handler)))
            })
            .flatten();
            if let Some((digit, handler)) = handler {
                if let Some(callback) = handler.borrow_mut().as_mut() {
                    if let Ok(value) = u8::try_from(digit) {
                        callback(value);
                    }
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
