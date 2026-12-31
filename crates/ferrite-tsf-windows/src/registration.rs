#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code)]

//! Registry and TSF profile registration for the Ferrite text service.

mod preflight;
mod registry_keys;

use std::fmt;
use std::path::{Path, PathBuf};

use windows::core::{Error, IUnknown, GUID, PCWSTR};
use windows::Win32::Foundation::{BOOL, WIN32_ERROR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, ITfInputProcessorProfiles, GUID_TFCAT_CATEGORY_OF_TIP,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED, GUID_TFCAT_TIP_KEYBOARD,
};

#[link(name = "input")]
extern "system" {
    #[link_name = "InstallLayoutOrTip"]
    fn install_layout_or_tip(psz: PCWSTR, dw_flags: u32) -> BOOL;
}

const ILOT_UNINSTALL: u32 = 0x1;

const TIP_CATEGORIES: [(GUID, GUID); 5] = [
    (GUID_TFCAT_CATEGORY_OF_TIP, GUID_TFCAT_TIP_KEYBOARD),
    (GUID_TFCAT_TIP_KEYBOARD, TEXT_SERVICE_CLSID),
    (GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, TEXT_SERVICE_CLSID),
    (GUID_TFCAT_TIPCAP_UIELEMENTENABLED, TEXT_SERVICE_CLSID),
    (GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, TEXT_SERVICE_CLSID),
];

fn layout_or_tip_string(langid: u16) -> Vec<u16> {
    let value = format!(
        "0x{:04X}:{}{};",
        langid,
        guid_to_registry_string(&TEXT_SERVICE_CLSID),
        guid_to_registry_string(&TEXT_SERVICE_PROFILE_GUID)
    );
    value.encode_utf16().chain(Some(0)).collect()
}

fn apply_layout_or_tip(langid: u16, flags: u32) -> Result<(), RegistrationError> {
    let wide = layout_or_tip_string(langid);
    let installed = unsafe { install_layout_or_tip(PCWSTR(wide.as_ptr()), flags) };
    if installed.as_bool() {
        return Ok(());
    }
    Err(RegistrationError::new(
        "InstallLayoutOrTip",
        format!("0x{:08X}", Error::from_win32().code().0 as u32),
    ))
}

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
    elevation_required: bool,
    rolled_back: bool,
}

impl RegistrationError {
    fn new(step: &'static str, detail: impl Into<String>) -> Self {
        Self {
            step,
            detail: detail.into(),
            elevation_required: false,
            rolled_back: false,
        }
    }

    fn elevation(detail: impl Into<String>) -> Self {
        Self {
            step: "preflight",
            detail: detail.into(),
            elevation_required: true,
            rolled_back: false,
        }
    }

    /// Whether re-running from an elevated (administrator) process should fix the failure.
    pub fn needs_elevation(&self) -> bool {
        self.elevation_required
            || self.detail.contains("0x80070005")
            || self.detail == "Win32 error 5"
            || self.detail.contains("Win32 error 5;")
    }

    /// Whether COM class registration written earlier in the same call was rolled back.
    pub fn rolled_back(&self) -> bool {
        self.rolled_back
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

fn create_com<T: windows::core::Interface>(
    clsid: &GUID,
    step: &'static str,
) -> Result<T, RegistrationError> {
    unsafe { CoCreateInstance(clsid, None::<&IUnknown>, CLSCTX_INPROC_SERVER) }
        .map_err(|error| RegistrationError::windows(step, error))
}

fn register_tsf_profile() -> Result<(), RegistrationError> {
    let profiles: ITfInputProcessorProfiles = create_com(
        &CLSID_TF_InputProcessorProfiles,
        "CoCreateInstance(ITfInputProcessorProfiles)",
    )?;
    let manager: ITfInputProcessorProfileMgr = create_com(
        &CLSID_TF_InputProcessorProfiles,
        "CoCreateInstance(ITfInputProcessorProfileMgr)",
    )?;
    let categories: ITfCategoryMgr =
        create_com(&CLSID_TF_CategoryMgr, "CoCreateInstance(ITfCategoryMgr)")?;

    unsafe { profiles.Register(&TEXT_SERVICE_CLSID) }.map_err(|error| {
        RegistrationError::windows("ITfInputProcessorProfiles::Register", error)
    })?;

    for (index, (category, item)) in TIP_CATEGORIES.iter().enumerate() {
        if let Err(error) =
            unsafe { categories.RegisterCategory(&TEXT_SERVICE_CLSID, category, item) }
        {
            for (done_category, done_item) in &TIP_CATEGORIES[..index] {
                let _ = unsafe {
                    categories.UnregisterCategory(&TEXT_SERVICE_CLSID, done_category, done_item)
                };
            }
            let _ = unsafe { profiles.Unregister(&TEXT_SERVICE_CLSID) };
            return Err(RegistrationError::windows(
                "ITfCategoryMgr::RegisterCategory",
                error,
            ));
        }
    }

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
    let rollback_categories = |categories: &ITfCategoryMgr,
                               profiles: &ITfInputProcessorProfiles| {
        for (category, item) in &TIP_CATEGORIES {
            let _ = unsafe { categories.UnregisterCategory(&TEXT_SERVICE_CLSID, category, item) };
        }
        let _ = unsafe { profiles.Unregister(&TEXT_SERVICE_CLSID) };
    };
    if let Err(error) = result {
        rollback_categories(&categories, &profiles);
        return Err(RegistrationError::windows(
            "ITfInputProcessorProfileMgr::RegisterProfile",
            error,
        ));
    }

    if let Err(error) = unsafe {
        profiles.EnableLanguageProfile(
            &TEXT_SERVICE_CLSID,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
            BOOL(1),
        )
    } {
        rollback_categories(&categories, &profiles);
        return Err(RegistrationError::windows(
            "ITfInputProcessorProfiles::EnableLanguageProfile",
            error,
        ));
    }

    let _ = apply_layout_or_tip(TEXT_SERVICE_LANGID, 0);
    Ok(())
}

fn unregister_tsf_profile() -> Result<(), RegistrationError> {
    let profiles: ITfInputProcessorProfiles = create_com(
        &CLSID_TF_InputProcessorProfiles,
        "CoCreateInstance(ITfInputProcessorProfiles)",
    )?;
    let manager: ITfInputProcessorProfileMgr = create_com(
        &CLSID_TF_InputProcessorProfiles,
        "CoCreateInstance(ITfInputProcessorProfileMgr)",
    )?;
    let categories: ITfCategoryMgr =
        create_com(&CLSID_TF_CategoryMgr, "CoCreateInstance(ITfCategoryMgr)")?;
    let _ = apply_layout_or_tip(TEXT_SERVICE_LANGID, ILOT_UNINSTALL);
    let _ = unsafe {
        manager.UnregisterProfile(
            &TEXT_SERVICE_CLSID,
            TEXT_SERVICE_LANGID,
            &TEXT_SERVICE_PROFILE_GUID,
            0,
        )
    };
    for (category, item) in &TIP_CATEGORIES {
        let _ = unsafe { categories.UnregisterCategory(&TEXT_SERVICE_CLSID, category, item) };
    }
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

/// Validate the DLL and running elevation before registration without changing the registry.
pub fn preflight_register(dll_path: &Path) -> Result<PathBuf, RegistrationError> {
    let dll_path = preflight::validate_dll(dll_path)?;
    preflight::ensure_elevated()?;
    Ok(dll_path)
}

/// Register the COM class and the TSF language profile for `dll_path`.
pub fn register_text_service(dll_path: &Path) -> Result<(), RegistrationError> {
    let dll_path = preflight_register(dll_path)?;
    with_com(|| {
        register_com_class(&dll_path)?;
        if let Err(mut error) = register_tsf_profile() {
            match unregister_com_class() {
                Ok(()) => error.rolled_back = true,
                Err(rollback_error) => {
                    error.detail = format!(
                        "{}; COM class rollback failed: {rollback_error}",
                        error.detail
                    );
                }
            }
            return Err(error);
        }
        Ok(())
    })?
}

/// Remove the TSF profile and the COM class registration.
pub fn unregister_text_service() -> Result<(), RegistrationError> {
    preflight::ensure_elevated()?;
    with_com(|| {
        let profile_error = unregister_tsf_profile().err();
        let class_error = unregister_com_class().err();
        match (profile_error, class_error) {
            (None, None) => Ok(()),
            (Some(error), None) | (None, Some(error)) => Err(error),
            (Some(mut profile), Some(class)) => {
                profile.detail = format!(
                    "{}; also failed to remove COM class: {}",
                    profile.detail, class.detail
                );
                Err(profile)
            }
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
