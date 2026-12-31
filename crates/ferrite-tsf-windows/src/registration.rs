#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code)]

//! Registry and TSF profile registration for the Ferrite text service.

mod registry_keys;

use std::fmt;
use std::path::Path;

use windows::core::{Error, IUnknown};
use windows::Win32::Foundation::{BOOL, WIN32_ERROR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, ITfInputProcessorProfiles,
};

use crate::tsf_bindings::{
    guid_to_registry_string, TEXT_SERVICE_CLSID, TEXT_SERVICE_DESCRIPTION, TEXT_SERVICE_LANGID,
    TEXT_SERVICE_PROFILE_GUID,
};
use registry_keys::{register_com_class, unregister_com_class, wide};

pub use registry_keys::registered_dll_path;

/// Failure reported by one registration or unregistration step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrationError {
    step: &'static str,
    detail: String,
}

impl RegistrationError {
    fn new(step: &'static str, detail: impl Into<String>) -> Self {
        Self {
            step,
            detail: detail.into(),
        }
    }

    fn windows(step: &'static str, error: Error) -> Self {
        Self::new(
            step,
            format!("0x{:08X}: {}", error.code().0 as u32, error.message()),
        )
    }

    fn registry(step: &'static str, code: WIN32_ERROR) -> Self {
        Self::new(step, format!("Win32 error {}", code.0))
    }
}

impl fmt::Display for RegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.step, self.detail)
    }
}

impl std::error::Error for RegistrationError {}

fn register_tsf_profile() -> Result<(), RegistrationError> {
    let profiles: ITfInputProcessorProfiles = unsafe {
        CoCreateInstance(
            &CLSID_TF_InputProcessorProfiles,
            None::<&IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
    }
    .map_err(|error| {
        RegistrationError::windows("CoCreateInstance(ITfInputProcessorProfiles)", error)
    })?;
    let manager: ITfInputProcessorProfileMgr = unsafe {
        CoCreateInstance(
            &CLSID_TF_InputProcessorProfiles,
            None::<&IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
    }
    .map_err(|error| {
        RegistrationError::windows("CoCreateInstance(ITfInputProcessorProfileMgr)", error)
    })?;

    unsafe { profiles.Register(&TEXT_SERVICE_CLSID) }.map_err(|error| {
        RegistrationError::windows("ITfInputProcessorProfiles::Register", error)
    })?;

    let description = wide(TEXT_SERVICE_DESCRIPTION);
    let description_slice = &description[..description.len() - 1];
    let result = unsafe {
        manager.RegisterProfile(
            &TEXT_SERVICE_CLSID,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
            description_slice,
            &[],
            0,
            HKL(std::ptr::null_mut()),
            0,
            BOOL(1),
            0,
        )
    };
    if let Err(error) = result {
        let _ = unsafe { profiles.Unregister(&TEXT_SERVICE_CLSID) };
        return Err(RegistrationError::windows(
            "ITfInputProcessorProfileMgr::RegisterProfile",
            error,
        ));
    }
    Ok(())
}

fn unregister_tsf_profile() -> Result<(), RegistrationError> {
    let profiles: ITfInputProcessorProfiles = unsafe {
        CoCreateInstance(
            &CLSID_TF_InputProcessorProfiles,
            None::<&IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
    }
    .map_err(|error| {
        RegistrationError::windows("CoCreateInstance(ITfInputProcessorProfiles)", error)
    })?;
    let manager: ITfInputProcessorProfileMgr = unsafe {
        CoCreateInstance(
            &CLSID_TF_InputProcessorProfiles,
            None::<&IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
    }
    .map_err(|error| {
        RegistrationError::windows("CoCreateInstance(ITfInputProcessorProfileMgr)", error)
    })?;
    let _ = unsafe {
        manager.UnregisterProfile(
            &TEXT_SERVICE_CLSID,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
            0,
        )
    };
    unsafe { profiles.Unregister(&TEXT_SERVICE_CLSID) }
        .map_err(|error| RegistrationError::windows("ITfInputProcessorProfiles::Unregister", error))
}

fn with_com<T>(action: impl FnOnce() -> T) -> Result<T, RegistrationError> {
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if init.0 < 0 {
        return Err(RegistrationError::windows(
            "CoInitializeEx",
            Error::from(init),
        ));
    }
    let outcome = action();
    unsafe { CoUninitialize() };
    Ok(outcome)
}

/// Register the COM class and the TSF language profile for `dll_path`.
pub fn register_text_service(dll_path: &Path) -> Result<(), RegistrationError> {
    let dll_path = std::path::absolute(dll_path)
        .map_err(|error| RegistrationError::new("resolve DLL path", error.to_string()))?;
    if !dll_path.is_file() {
        return Err(RegistrationError::new(
            "validate DLL",
            format!("{} is not a file", dll_path.display()),
        ));
    }
    with_com(|| {
        register_com_class(&dll_path)?;
        if let Err(error) = register_tsf_profile() {
            let _ = unregister_com_class();
            return Err(error);
        }
        Ok(())
    })?
}

/// Remove the TSF profile and the COM class registration.
pub fn unregister_text_service() -> Result<(), RegistrationError> {
    with_com(|| {
        let profile_error = unregister_tsf_profile().err();
        let class_error = unregister_com_class().err();
        match profile_error.or(class_error) {
            Some(error) => Err(error),
            None => Ok(()),
        }
    })?
}

/// Human-readable summary of the static registration identifiers.
pub fn describe_text_service() -> String {
    format!(
        "CLSID: {}\nProfile: {}\nLangID: 0x{:04X}\nDescription: {}\nDLL: {}",
        guid_to_registry_string(&TEXT_SERVICE_CLSID),
        guid_to_registry_string(&TEXT_SERVICE_PROFILE_GUID),
        TEXT_SERVICE_LANGID,
        TEXT_SERVICE_DESCRIPTION,
        crate::tsf_bindings::TEXT_SERVICE_DLL_NAME,
    )
}

#[cfg(test)]
mod tests;
