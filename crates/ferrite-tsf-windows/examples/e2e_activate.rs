//! CI-only helper: activates the registered Ferrite TSF profile for this logon session.
//!
//! This is not a user-facing installer command; it exists so the GitHub Actions
//! real-host smoke test can switch the runner session to the Ferrite profile
//! before launching Notepad.
#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code)]

use std::{process, ptr};

use ferrite_tsf_windows::{TEXT_SERVICE_CLSID, TEXT_SERVICE_LANGID, TEXT_SERVICE_PROFILE_GUID};
use windows::core::Interface;
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, ITfInputProcessorProfiles,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_ENABLEPROFILE, TF_IPPMF_FORPROCESS,
    TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};

fn activate_with(manager: &ITfInputProcessorProfileMgr, label: &str, flags: u32) -> bool {
    let result = unsafe {
        manager.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_CLSID,
            &TEXT_SERVICE_PROFILE_GUID,
            HKL(ptr::null_mut()),
            flags,
        )
    };
    println!("ActivateProfile {label} flags=0x{flags:08X}: {result:?}");
    result.is_ok()
}

fn main() {
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        println!("CoInitializeEx: {init:?}");
        let profiles: ITfInputProcessorProfiles =
            match CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) {
                Ok(profiles) => profiles,
                Err(error) => {
                    println!("CoCreateInstance failed: {error:?}");
                    process::exit(1);
                }
            };
        let manager: ITfInputProcessorProfileMgr = match profiles.cast() {
            Ok(manager) => manager,
            Err(error) => {
                println!("cast failed: {error:?}");
                process::exit(1);
            }
        };
        match profiles.GetCurrentLanguage() {
            Ok(langid) => println!("current language: 0x{langid:04X}"),
            Err(error) => println!("GetCurrentLanguage failed: {error:?}"),
        }
        let enable = profiles.EnableLanguageProfile(
            &TEXT_SERVICE_CLSID,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
            BOOL(1),
        );
        println!("EnableLanguageProfile: {enable:?}");
        let language = profiles.ActivateLanguageProfile(
            &TEXT_SERVICE_CLSID,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
        );
        println!("ActivateLanguageProfile: {language:?}");
        let dont_care = TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
        let candidates = [
            (
                "session+enable+dontcare",
                TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | dont_care,
            ),
            (
                "session+enable",
                TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE,
            ),
            (
                "process+enable+dontcare",
                TF_IPPMF_FORPROCESS | TF_IPPMF_ENABLEPROFILE | dont_care,
            ),
            (
                "process+enable",
                TF_IPPMF_FORPROCESS | TF_IPPMF_ENABLEPROFILE,
            ),
            ("dontcare", dont_care),
        ];
        let mut activated = false;
        for (label, flags) in candidates {
            if activate_with(&manager, label, flags) {
                activated = true;
                break;
            }
        }
        if !activated {
            println!("all ActivateProfile attempts failed");
            process::exit(1);
        }
        println!("activated ferrite profile");
    }
}
