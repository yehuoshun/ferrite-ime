//! CI-only helper: activates the registered Ferrite TSF profile for this logon session.
//!
//! GitHub's Windows runner only has the en-US language installed, so when the
//! product's zh-CN profile cannot be activated this helper registers a
//! test-only en-US profile under the same CLSID/profile GUID, activates it, and
//! unregisters it via the `cleanup` argument. This is not shipped to users.
#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code)]

use std::{env, process, ptr};

use ferrite_tsf_windows::{
    TEXT_SERVICE_CLSID, TEXT_SERVICE_DESCRIPTION, TEXT_SERVICE_LANGID, TEXT_SERVICE_PROFILE_GUID,
};
use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, HKL};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, ITfInputProcessorProfiles,
    GUID_TFCAT_TIP_KEYBOARD, TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
    TF_IPPMF_ENABLEPROFILE, TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

const E2E_LANGID: u16 = 0x0409;
const ILOT_UNINSTALL: u32 = 0x1;

type InstallLayoutOrTipFn = unsafe extern "system" fn(*const u16, u32) -> BOOL;

fn install_layout_or_tip(psz: *const u16, flags: u32) -> Option<BOOL> {
    let library = "input.dll\0".encode_utf16().collect::<Vec<u16>>();
    unsafe {
        let module = LoadLibraryW(PCWSTR(library.as_ptr())).ok()?;
        let pointer = GetProcAddress(module, PCSTR(c"InstallLayoutOrTip".as_ptr().cast()))?;
        // SAFETY: `InstallLayoutOrTip` has the C signature `BOOL(LPCWSTR, DWORD)`.
        let function: InstallLayoutOrTipFn = std::mem::transmute(pointer);
        Some(function(psz, flags))
    }
}

fn layout_or_tip_string(langid: u16) -> Vec<u16> {
    fn guid(guid: &windows::core::GUID) -> String {
        format!(
            "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
            guid.data1,
            guid.data2,
            guid.data3,
            guid.data4[0],
            guid.data4[1],
            guid.data4[2],
            guid.data4[3],
            guid.data4[4],
            guid.data4[5],
            guid.data4[6],
            guid.data4[7]
        )
    }
    format!(
        "0x{:04X}:{}{};",
        langid,
        guid(&TEXT_SERVICE_CLSID),
        guid(&TEXT_SERVICE_PROFILE_GUID)
    )
    .encode_utf16()
    .chain(Some(0))
    .collect()
}

fn apply_layout(langid: u16, flags: u32, label: &str) {
    let wide = layout_or_tip_string(langid);
    match install_layout_or_tip(wide.as_ptr(), flags) {
        Some(ok) => println!(
            "InstallLayoutOrTip {label} flags=0x{flags:X}: ok={}",
            ok.as_bool()
        ),
        None => println!("InstallLayoutOrTip {label} flags=0x{flags:X}: unavailable"),
    }
}

fn hkl_text(hkl: HKL) -> String {
    format!("0x{:016X}", hkl.0 as usize)
}

fn print_active_profile(manager: &ITfInputProcessorProfileMgr) {
    let mut profile = TF_INPUTPROCESSORPROFILE::default();
    match unsafe { manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut profile) } {
        Ok(()) => println!(
            "active profile: clsid_match={} guid_match={} lang=0x{:04X} flags=0x{:X} catid={:?} clsid={:?} guid={:?}",
            profile.clsid == TEXT_SERVICE_CLSID,
            profile.guidProfile == TEXT_SERVICE_PROFILE_GUID,
            profile.langid,
            profile.dwFlags,
            profile.catid,
            profile.clsid,
            profile.guidProfile
        ),
        Err(error) => println!("GetActiveProfile failed: {error:?}"),
    }
}

fn pump_messages(duration: std::time::Duration) {
    let deadline = std::time::Instant::now() + duration;
    let mut msg = MSG::default();
    while std::time::Instant::now() < deadline {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn is_active(manager: &ITfInputProcessorProfileMgr) -> bool {
    let mut profile = TF_INPUTPROCESSORPROFILE::default();
    if unsafe { manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut profile) }.is_err() {
        return false;
    }
    profile.clsid == TEXT_SERVICE_CLSID && (profile.dwFlags & 1) != 0
}

fn open_manager() -> (ITfInputProcessorProfiles, ITfInputProcessorProfileMgr) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
                .expect("create ITfInputProcessorProfiles");
        let manager: ITfInputProcessorProfileMgr =
            profiles.cast().expect("cast ITfInputProcessorProfileMgr");
        (profiles, manager)
    }
}

fn activate(manager: &ITfInputProcessorProfileMgr, langid: u16, label: &str, hkl: HKL) -> bool {
    let flags =
        TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
    let result = unsafe {
        manager.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            langid,
            &TEXT_SERVICE_CLSID,
            &TEXT_SERVICE_PROFILE_GUID,
            hkl,
            flags,
        )
    };
    println!(
        "ActivateProfile {label} lang=0x{langid:04X} flags=0x{flags:08X} hkl={}: {result:?}",
        hkl_text(hkl)
    );
    result.is_ok()
}

fn main() {
    let cleanup = env::args().any(|arg| arg == "cleanup");
    let status = env::args().any(|arg| arg == "status");
    let (profiles, manager) = open_manager();
    if cleanup {
        apply_layout(E2E_LANGID, ILOT_UNINSTALL, "en-US uninstall");
        let result = unsafe {
            manager.UnregisterProfile(
                &TEXT_SERVICE_CLSID,
                E2E_LANGID,
                &TEXT_SERVICE_PROFILE_GUID,
                0,
            )
        };
        println!("UnregisterProfile en-US test profile: {result:?}");
        return;
    }
    if status {
        print_active_profile(&manager);
        if is_active(&manager) {
            println!("ferrite profile is active");
            return;
        }
        println!("ferrite profile is NOT active");
        process::exit(1);
    }
    let thread_hkl = unsafe { GetKeyboardLayout(0) };
    println!("thread keyboard layout: {}", hkl_text(thread_hkl));
    unsafe {
        if let Ok(langid) = profiles.GetCurrentLanguage() {
            println!("current language: 0x{langid:04X}");
        }
    }
    if activate(
        &manager,
        TEXT_SERVICE_LANGID,
        "zh-CN product profile",
        HKL(ptr::null_mut()),
    ) {
        pump_messages(std::time::Duration::from_secs(3));
        print_active_profile(&manager);
        println!("activated ferrite profile active={}", is_active(&manager));
        return;
    }
    println!("zh-CN profile not activatable here; registering en-US test profile");
    let description: Vec<u16> = TEXT_SERVICE_DESCRIPTION
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let description_slice = &description[..description.len() - 1];
    let registered = unsafe {
        manager.RegisterProfile(
            &TEXT_SERVICE_CLSID,
            E2E_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
            description_slice,
            &[],
            0,
            HKL(ptr::null_mut()),
            0,
            BOOL(1),
            0,
        )
    };
    println!("RegisterProfile en-US test profile: {registered:?}");
    apply_layout(E2E_LANGID, 0, "en-US install");
    let enabled = unsafe {
        profiles.EnableLanguageProfile(
            &TEXT_SERVICE_CLSID,
            E2E_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
            BOOL(1),
        )
    };
    println!("EnableLanguageProfile en-US: {enabled:?}");
    let changed = unsafe { profiles.ChangeCurrentLanguage(E2E_LANGID) };
    println!("ChangeCurrentLanguage en-US: {changed:?}");
    let language = unsafe {
        profiles.ActivateLanguageProfile(
            &TEXT_SERVICE_CLSID,
            E2E_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
        )
    };
    println!("ActivateLanguageProfile en-US: {language:?}");
    let default_result = unsafe {
        profiles.SetDefaultLanguageProfile(
            E2E_LANGID,
            &TEXT_SERVICE_CLSID,
            &TEXT_SERVICE_PROFILE_GUID,
        )
    };
    println!("SetDefaultLanguageProfile en-US: {default_result:?}");
    let mut profile = TF_INPUTPROCESSORPROFILE::default();
    let queried = unsafe {
        manager.GetProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            E2E_LANGID,
            &TEXT_SERVICE_CLSID,
            &TEXT_SERVICE_PROFILE_GUID,
            HKL(ptr::null_mut()),
            &mut profile,
        )
    };
    println!(
        "GetProfile en-US: {queried:?} flags=0x{:X} caps=0x{:X} catid={:?} hkl={}",
        profile.dwFlags,
        profile.dwCaps,
        profile.catid,
        if profile.hkl == thread_hkl {
            "match"
        } else {
            "diff"
        }
    );
    if !activate(
        &manager,
        E2E_LANGID,
        "en-US test profile",
        HKL(ptr::null_mut()),
    ) {
        process::exit(1);
    }
    print_active_profile(&manager);
    match unsafe {
        CoCreateInstance::<_, windows::core::IUnknown>(
            &TEXT_SERVICE_CLSID,
            None,
            CLSCTX_INPROC_SERVER,
        )
    } {
        Ok(_) => println!("CoCreateInstance(ferrite TIP)=Ok"),
        Err(error) => println!("CoCreateInstance(ferrite TIP)=Err({error:?})"),
    }
    pump_messages(std::time::Duration::from_secs(3));
    print_active_profile(&manager);
    println!("activated ferrite profile active={}", is_active(&manager));
}
