//! CI-only foreground window host: activates the Ferrite TSF profile from the
//! window's own UI thread (TSF requires the caller to share the foreground
//! window's thread), types `nihao `, and reports whether the TIP was loaded.

use std::{env, ptr, thread, time::Duration};

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, SetFocus, HKL, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, GUID_TFCAT_TIP_KEYBOARD,
    TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_ENABLEPROFILE,
    TF_IPPMF_FORPROCESS, TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetWindowTextW,
    IsWindowVisible, PeekMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow,
    TranslateMessage, ES_AUTOHSCROLL, MSG, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CHILD,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use ferrite_tsf_windows::{TEXT_SERVICE_CLSID, TEXT_SERVICE_PROFILE_GUID};

const E2E_LANGID: u16 = 0x0409;

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn pump(duration: Duration) {
    let end = std::time::Instant::now() + duration;
    while std::time::Instant::now() < end {
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(
                &mut message,
                None,
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::PM_REMOVE,
            )
            .as_bool()
            {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn active_profile() -> TF_INPUTPROCESSORPROFILE {
    let manager: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
            .expect("create ITfInputProcessorProfileMgr");
    let mut profile = TF_INPUTPROCESSORPROFILE::default();
    let _ = unsafe { manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut profile) };
    profile
}

fn report_active(label: &str) {
    let profile = active_profile();
    println!(
        "HOST_ACTIVE[{label}] clsid_match={} guid_match={} lang=0x{:04X} flags=0x{:X}",
        profile.clsid == TEXT_SERVICE_CLSID,
        profile.guidProfile == TEXT_SERVICE_PROFILE_GUID,
        profile.langid,
        profile.dwFlags
    );
}

fn activate(flags: u32, label: &str) {
    let manager: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
            .expect("create ITfInputProcessorProfileMgr");
    let result = unsafe {
        manager.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            E2E_LANGID,
            &TEXT_SERVICE_CLSID,
            &TEXT_SERVICE_PROFILE_GUID,
            HKL(ptr::null_mut()),
            flags,
        )
    };
    println!("HOST_ACTIVATE[{label}] flags=0x{flags:08X}: {result:?}");
}

fn press_key(vk: u8) {
    unsafe {
        keybd_event(vk, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
    }
    pump(Duration::from_millis(120));
}

fn type_text(text: &str) {
    for ch in text.chars() {
        let vk = match ch {
            ' ' => 0x20,
            '.' => 0xbe,
            _ => ch.to_ascii_uppercase() as u8,
        };
        press_key(vk);
    }
}

fn edit_text(edit: HWND) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetWindowTextW(edit, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

fn clear_edit(edit: HWND) {
    unsafe {
        let _ = SetWindowTextW(edit, w!(""));
    }
    pump(Duration::from_millis(150));
}

fn candidate_window_visible() -> bool {
    unsafe {
        FindWindowW(w!("FerriteImeCandidateWindow"), None)
            .map(|hwnd| IsWindowVisible(hwnd).as_bool())
            .unwrap_or(false)
    }
}

pub fn run() -> i32 {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let class_name = w!("FerriteE2EHost");
    let class = windows::Win32::UI::WindowsAndMessaging::WNDCLASSEXW {
        cbSize: std::mem::size_of::<windows::Win32::UI::WindowsAndMessaging::WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(window_proc),
        hInstance: windows::Win32::Foundation::HINSTANCE(
            unsafe { GetModuleHandleW(None) }.expect("module handle").0,
        ),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::RegisterClassExW(&class);
    }
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("Ferrite E2E Host"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            500,
            120,
            HWND::default(),
            None,
            class.hInstance,
            None,
        )
    }
    .expect("create host window");
    let edit = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            10,
            10,
            460,
            30,
            hwnd,
            None,
            class.hInstance,
            None,
        )
    }
    .expect("create edit control");
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(edit);
    }
    pump(Duration::from_millis(500));
    println!("HOST_FOCUSED foreground={}", unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == hwnd
    });

    activate(
        TF_IPPMF_FORPROCESS | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        "for-process",
    );
    pump(Duration::from_millis(800));
    report_active("after-for-process");
    activate(
        TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        "for-session",
    );
    pump(Duration::from_millis(800));
    report_active("after-for-session");

    clear_edit(edit);
    type_text("nihao");
    pump(Duration::from_millis(500));
    println!(
        "HOST_CANDIDATE_WINDOW_VISIBLE={}",
        candidate_window_visible()
    );
    press_key(0x20);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT={}", edit_text(edit));
    println!(
        "HOST_CANDIDATE_WINDOW_HIDDEN={}",
        !candidate_window_visible()
    );
    clear_edit(edit);
    type_text("nihao");
    press_key(0x28);
    press_key(0x20);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_ARROW={}", edit_text(edit));
    clear_edit(edit);
    type_text("nihao");
    press_key(0xbe);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_PUNCT={}", edit_text(edit));
    clear_edit(edit);
    press_key(0xbe);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_PUNCT_ONLY={}", edit_text(edit));
    clear_edit(edit);
    type_text("nihao");
    press_key(0x0d);
    pump(Duration::from_millis(800));
    println!("HOST_TEXT_ENTER={}", edit_text(edit));
    let loaded = unsafe { GetModuleHandleW(w!("ferrite_tsf_windows.dll")) }.is_ok();
    println!("HOST_DLL_LOADED={loaded}");
    if let Ok(path) = env::var("FERRITE_DEBUG_LOG") {
        println!("HOST_DEBUG_LOG={path}");
        if let Ok(content) = std::fs::read_to_string(path) {
            println!("HOST_DEBUG_LOG_CONTENT={content}");
        }
    }
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    0
}
