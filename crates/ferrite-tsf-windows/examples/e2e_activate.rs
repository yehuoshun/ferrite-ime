//! CI-only helper: activates the registered Ferrite TSF profile for this logon session.
//!
//! This is not a user-facing installer command; it exists so the GitHub Actions
//! real-host smoke test can switch the runner session to the Ferrite profile
//! before launching Notepad.
#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code)]

use std::ptr;

use ferrite_tsf_windows::{TEXT_SERVICE_CLSID, TEXT_SERVICE_LANGID, TEXT_SERVICE_PROFILE_GUID};
use windows::core::Interface;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, ITfInputProcessorProfiles,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_ENABLEPROFILE, TF_IPPMF_FORSESSION,
    TF_PROFILETYPE_INPUTPROCESSOR,
};

fn main() {
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        println!("CoInitializeEx: {init:?}");
        let profiles: ITfInputProcessorProfiles =
            match CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) {
                Ok(profiles) => profiles,
                Err(error) => {
                    println!("CoCreateInstance failed: {error:?}");
                    std::process::exit(1);
                }
            };
        println!("CoCreateInstance ok");
        let manager: ITfInputProcessorProfileMgr = match profiles.cast() {
            Ok(manager) => manager,
            Err(error) => {
                println!("cast to ITfInputProcessorProfileMgr failed: {error:?}");
                std::process::exit(1);
            }
        };
        let flags =
            TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
        match manager.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_CLSID,
            &TEXT_SERVICE_PROFILE_GUID,
            HKL(ptr::null_mut()),
            flags,
        ) {
            Ok(()) => println!("activated ferrite profile"),
            Err(error) => {
                println!("ActivateProfile failed: {error:?}");
                std::process::exit(1);
            }
        }
    }
}
