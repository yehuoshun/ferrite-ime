#![cfg(all(windows, feature = "com"))]

use windows::core::{Error, GUID, PCSTR, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, ITfInputProcessorProfiles, GUID_TFCAT_CATEGORY_OF_TIP,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED, GUID_TFCAT_TIP_KEYBOARD,
};

use super::{create_com, wide, RegistrationError};
use crate::tsf_bindings::{
    guid_to_registry_string, TEXT_SERVICE_CLSID, TEXT_SERVICE_DESCRIPTION, TEXT_SERVICE_LANGID,
    TEXT_SERVICE_PROFILE_GUID,
};

type InstallLayoutOrTipFn = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;

const ILOT_UNINSTALL: u32 = 0x1;

fn install_layout_or_tip(layout: &[u16], flags: u32) -> Result<BOOL, String> {
    let library = "input.dll\0".encode_utf16().collect::<Vec<u16>>();
    let module = unsafe { LoadLibraryW(PCWSTR(library.as_ptr())) }
        .map_err(|error| format!("LoadLibraryW(input.dll): {error}"))?;
    let pointer = unsafe { GetProcAddress(module, PCSTR(c"InstallLayoutOrTip".as_ptr().cast())) }
        .ok_or_else(|| "GetProcAddress(input.dll!InstallLayoutOrTip)".to_string())?;
    // SAFETY: `InstallLayoutOrTip` has the C signature `BOOL(LPCWSTR, DWORD)`.
    let function: InstallLayoutOrTipFn = unsafe { std::mem::transmute(pointer) };
    Ok(unsafe { function(PCWSTR(layout.as_ptr()), flags) })
}

const TIP_CATEGORIES: [(GUID, GUID); 5] = [
    (GUID_TFCAT_CATEGORY_OF_TIP, GUID_TFCAT_TIP_KEYBOARD),
    (GUID_TFCAT_TIP_KEYBOARD, TEXT_SERVICE_CLSID),
    (GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, TEXT_SERVICE_CLSID),
    (GUID_TFCAT_TIPCAP_UIELEMENTENABLED, TEXT_SERVICE_CLSID),
    (GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, TEXT_SERVICE_CLSID),
];

fn layout_or_tip_string(langid: u16) -> Vec<u16> {
    format!(
        "0x{:04X}:{}{};",
        langid,
        guid_to_registry_string(&TEXT_SERVICE_CLSID),
        guid_to_registry_string(&TEXT_SERVICE_PROFILE_GUID)
    )
    .encode_utf16()
    .chain(Some(0))
    .collect()
}

fn apply_layout_or_tip(langid: u16, flags: u32) -> Result<(), RegistrationError> {
    let layout = layout_or_tip_string(langid);
    let installed = install_layout_or_tip(&layout, flags)
        .map_err(|detail| RegistrationError::new("InstallLayoutOrTip", detail))?;
    if installed.as_bool() {
        return Ok(());
    }
    Err(RegistrationError::new(
        "InstallLayoutOrTip",
        format!("0x{:08X}", Error::from_win32().code().0 as u32),
    ))
}

fn rollback_categories(categories: &ITfCategoryMgr, profiles: &ITfInputProcessorProfiles) {
    for (category, item) in &TIP_CATEGORIES {
        let _ = unsafe { categories.UnregisterCategory(&TEXT_SERVICE_CLSID, category, item) };
    }
    let _ = unsafe { profiles.Unregister(&TEXT_SERVICE_CLSID) };
}

pub(super) fn register_tsf_profile() -> Result<(), RegistrationError> {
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

pub(super) fn unregister_tsf_profile() -> Result<(), RegistrationError> {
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
