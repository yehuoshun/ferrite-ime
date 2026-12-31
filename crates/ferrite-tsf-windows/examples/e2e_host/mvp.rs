//! Real-host MVP interaction scenarios exercised by the CI-only E2E test.
//!
//! Each scenario drives the foreground edit control with real keyboard events
//! through the registered TSF text service, then prints a `HOST_*` result line
//! that the workflow asserts on.

use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, FindWindowW, GetClientRect, PostMessageW, SetForegroundWindow,
    ShowWindow, SW_SHOW, WINDOW_EX_STYLE, WM_LBUTTONUP, WM_MOUSEMOVE, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE,
};

use super::{candidate_window_visible, clear_edit, edit_text, press_key, pump, type_text};

const VK_BACKSPACE: u8 = 0x08;
const VK_ESCAPE: u8 = 0x1b;
const VK_SHIFT: u8 = 0x10;
const VK_SPACE: u8 = 0x20;
const VK_PAGE_UP: u8 = 0x21;
const VK_PAGE_DOWN: u8 = 0x22;
const VK_2: u8 = 0x32;

pub(super) fn run_standard(hwnd: HWND, edit: HWND) {
    // Space commits the highlighted candidate.
    clear_edit(edit);
    type_text("beijing");
    pump(Duration::from_millis(500));
    println!(
        "HOST_CANDIDATE_WINDOW_VISIBLE={}",
        candidate_window_visible()
    );
    press_key(VK_SPACE);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT={}", edit_text(edit));
    println!(
        "HOST_CANDIDATE_WINDOW_HIDDEN={}",
        !candidate_window_visible()
    );

    // Down arrow moves the highlight to the second candidate.
    clear_edit(edit);
    type_text("beijing");
    press_key(0x28);
    press_key(VK_SPACE);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_ARROW={}", edit_text(edit));

    // Punctuation after a composition appends full-width punctuation.
    clear_edit(edit);
    type_text("beijing");
    press_key(0xbe);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_PUNCT={}", edit_text(edit));
    // Standalone punctuation also maps to full-width.
    clear_edit(edit);
    press_key(0xbe);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_PUNCT_ONLY={}", edit_text(edit));

    // Enter commits the highlighted candidate.
    clear_edit(edit);
    type_text("beijing");
    press_key(0x0d);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_ENTER={}", edit_text(edit));

    // Digit 2 selects the second candidate directly.
    clear_edit(edit);
    type_text("beijing");
    pump(Duration::from_millis(500));
    press_key(VK_2);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_DIGIT={}", edit_text(edit));

    // Shift toggles to English (raw ascii), then back to Chinese.
    clear_edit(edit);
    press_key(VK_SHIFT);
    type_text("ab");
    press_key(VK_SHIFT);
    type_text("beijing");
    pump(Duration::from_millis(500));
    println!("HOST_SHIFT_CANDIDATES={}", candidate_window_visible());
    press_key(VK_SPACE);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_SHIFT={}", edit_text(edit));

    // Backspace drops the trailing key and restores the `beijing` candidates.
    clear_edit(edit);
    type_text("beijingg");
    press_key(VK_BACKSPACE);
    pump(Duration::from_millis(300));
    press_key(VK_SPACE);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_BACKSPACE={}", edit_text(edit));

    // Escape clears the composition and hides the candidate window.
    clear_edit(edit);
    type_text("beijing");
    pump(Duration::from_millis(500));
    let before_escape = candidate_window_visible();
    press_key(VK_ESCAPE);
    pump(Duration::from_millis(500));
    println!("HOST_ESCAPE_VISIBLE_BEFORE={before_escape}");
    println!("HOST_TEXT_ESCAPE={}", edit_text(edit));
    println!("HOST_ESCAPE_HIDDEN={}", !candidate_window_visible());

    // Clicking the second candidate commits it through the same key sink.
    clear_edit(edit);
    type_text("beijing");
    pump(Duration::from_millis(500));
    click_second_candidate();
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_CLICK={}", edit_text(edit));

    // A word from the real dictionary, independent of the old demo entry.
    clear_edit(edit);
    type_text("zhongguo");
    pump(Duration::from_millis(500));
    println!("HOST_NEW_WORD_CANDIDATES={}", candidate_window_visible());
    press_key(VK_SPACE);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_NEW_WORD={}", edit_text(edit));

    // Losing focus to another window hides the candidate window.
    clear_edit(edit);
    type_text("beijing");
    pump(Duration::from_millis(500));
    let shown_before_blur = candidate_window_visible();
    let blur_target = create_blur_target();
    unsafe {
        let _ = ShowWindow(blur_target, SW_SHOW);
        let _ = SetForegroundWindow(blur_target);
        let _ = SetFocus(blur_target);
    }
    pump(Duration::from_millis(800));
    println!("HOST_BLUR_VISIBLE_BEFORE={shown_before_blur}");
    println!(
        "HOST_CANDIDATE_WINDOW_HIDDEN_ON_BLUR={}",
        !candidate_window_visible()
    );
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(edit);
        let _ = DestroyWindow(blur_target);
    }
    pump(Duration::from_millis(400));
}

/// Runs with `candidate_count=1` so `beijing` has multiple pages and page keys matter.
pub(super) fn run_paged(edit: HWND) {
    // PageDown then PageUp returns to page 1; no candidate has been learned yet.
    clear_edit(edit);
    type_text("beijing");
    pump(Duration::from_millis(600));
    println!("HOST_PAGE_CANDIDATES={}", candidate_window_visible());
    press_key(VK_PAGE_DOWN);
    press_key(VK_PAGE_UP);
    pump(Duration::from_millis(250));
    press_key(VK_SPACE);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_PAGE_PREV={}", edit_text(edit));

    clear_edit(edit);
    type_text("beijing");
    pump(Duration::from_millis(500));
    press_key(VK_PAGE_DOWN);
    pump(Duration::from_millis(250));
    press_key(VK_SPACE);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_PAGE_NEXT={}", edit_text(edit));
}

/// Runs after the profile/COM class are unregistered: keys must pass through.
pub(super) fn run_unregistered(edit: HWND) {
    clear_edit(edit);
    type_text("nihao");
    pump(Duration::from_millis(500));
    println!("HOST_UNREGISTERED_TEXT={}", edit_text(edit));
    println!(
        "HOST_UNREGISTERED_CANDIDATES={}",
        candidate_window_visible()
    );
}

fn click_second_candidate() {
    let Ok(candidate) = (unsafe { FindWindowW(w!("FerriteImeCandidateWindow"), None) }) else {
        println!("HOST_CLICK_WINDOW_FOUND=False");
        return;
    };
    let mut rect = RECT::default();
    if unsafe { GetClientRect(candidate, &mut rect) }.is_err() {
        println!("HOST_CLICK_WINDOW_FOUND=False");
        return;
    }
    // `beijing` shows four equal-width two-character candidates on one page,
    // so the client width is `padding * 2 + 4 * item_width + 3 * gap` with the
    // default metrics. Click the centre of the second item instead of a fixed
    // window fraction, which only lands on the second item for two candidates.
    const CANDIDATE_COUNT: i32 = 4;
    const PADDING: i32 = 8;
    const GAP: i32 = 4;
    let item_width = (rect.right - PADDING * 2 - GAP * (CANDIDATE_COUNT - 1)) / CANDIDATE_COUNT;
    let x = PADDING + item_width + GAP + item_width / 2;
    let y = rect.bottom / 2;
    let lparam = LPARAM((((y & 0xffff) << 16) | (x & 0xffff)) as isize);
    unsafe {
        let _ = PostMessageW(candidate, WM_MOUSEMOVE, WPARAM(0), lparam);
        let _ = PostMessageW(candidate, WM_LBUTTONUP, WPARAM(0), lparam);
    }
    println!("HOST_CLICK_WINDOW_FOUND=True");
}

fn create_blur_target() -> HWND {
    let hinstance = HINSTANCE(unsafe { GetModuleHandleW(None) }.expect("module handle").0);
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("FerriteE2EHost"),
            w!("Ferrite E2E Blur Target"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            640,
            120,
            260,
            100,
            HWND::default(),
            None,
            hinstance,
            None,
        )
    }
    .expect("create blur target")
}
