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

fn main() -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        let manager: ITfInputProcessorProfileMgr = profiles.cast()?;
        let flags =
            TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
        manager.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_CLSID,
            &TEXT_SERVICE_PROFILE_GUID,
            HKL(ptr::null_mut()),
            flags,
        )?;
        println!("activated ferrite profile");
    }
    Ok(())
}
