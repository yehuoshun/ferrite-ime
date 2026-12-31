use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_CREATE_SUB_KEY, KEY_QUERY_VALUE, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ,
};

use super::RegistrationError;
use crate::tsf_bindings::{guid_to_registry_string, TEXT_SERVICE_CLSID, TEXT_SERVICE_DESCRIPTION};

struct OwnedKey(HKEY);

impl Drop for OwnedKey {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(super) fn clsid_key_path() -> String {
    format!(
        "Software\\Classes\\CLSID\\{}",
        guid_to_registry_string(&TEXT_SERVICE_CLSID)
    )
}

fn create_key(
    parent: HKEY,
    subkey: &str,
    sam: REG_SAM_FLAGS,
) -> Result<OwnedKey, RegistrationError> {
    let subkey_wide = wide(subkey);
    let mut key = HKEY::default();
    let result = unsafe {
        RegCreateKeyExW(
            parent,
            PCWSTR(subkey_wide.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            sam,
            None,
            &mut key,
            None,
        )
    };
    if result != ERROR_SUCCESS {
        return Err(RegistrationError::registry("RegCreateKeyExW", result));
    }
    Ok(OwnedKey(key))
}

fn set_string(key: &OwnedKey, name: Option<&str>, value: &str) -> Result<(), RegistrationError> {
    let value_wide = wide(value);
    set_utf16(key, name, &value_wide)
}

fn set_utf16(key: &OwnedKey, name: Option<&str>, value: &[u16]) -> Result<(), RegistrationError> {
    let data: Vec<u8> = value.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let name_wide = name.map(wide);
    let value_name = match &name_wide {
        Some(wide_name) => PCWSTR(wide_name.as_ptr()),
        None => PCWSTR::null(),
    };
    let result = unsafe { RegSetValueExW(key.0, value_name, 0, REG_SZ, Some(&data)) };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(RegistrationError::registry("RegSetValueExW", result))
    }
}

fn set_os_string(
    key: &OwnedKey,
    name: Option<&str>,
    value: &OsStr,
) -> Result<(), RegistrationError> {
    let value_wide: Vec<u16> = value.encode_wide().chain(std::iter::once(0)).collect();
    set_utf16(key, name, &value_wide)
}

pub(super) fn register_com_class(dll_path: &Path) -> Result<(), RegistrationError> {
    let sam = REG_SAM_FLAGS(KEY_SET_VALUE.0 | KEY_CREATE_SUB_KEY.0);
    let key = create_key(HKEY_CURRENT_USER, &clsid_key_path(), sam)?;
    set_string(&key, None, TEXT_SERVICE_DESCRIPTION)?;
    let inproc = create_key(key.0, "InprocServer32", sam)?;
    set_os_string(&inproc, None, dll_path.as_os_str())?;
    set_string(&inproc, Some("ThreadingModel"), "Apartment")?;
    Ok(())
}

pub(super) fn unregister_com_class() -> Result<(), RegistrationError> {
    let key_wide = wide(&clsid_key_path());
    let result = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key_wide.as_ptr())) };
    if result != ERROR_SUCCESS && result != ERROR_FILE_NOT_FOUND {
        return Err(RegistrationError::registry("RegDeleteTreeW", result));
    }
    let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(key_wide.as_ptr())) };
    Ok(())
}

/// Read the DLL path stored in `InprocServer32`, or `None` if not registered.
pub fn registered_dll_path() -> Result<Option<PathBuf>, RegistrationError> {
    let key_path = format!("{}\\\\InprocServer32", clsid_key_path());
    let key_wide = wide(&key_path);
    let mut key = HKEY::default();
    let result = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_wide.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
    };
    if result == ERROR_FILE_NOT_FOUND || result.0 == 3 {
        return Ok(None);
    }
    if result != ERROR_SUCCESS {
        return Err(RegistrationError::registry("RegOpenKeyExW", result));
    }
    let key = OwnedKey(key);
    let mut buffer = vec![0u8; 4096];
    let mut size = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
    let result = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR::null(),
            None,
            None,
            Some(buffer.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return Err(RegistrationError::registry("RegQueryValueExW", result));
    }
    let bytes = buffer.get(..size as usize).ok_or_else(|| {
        RegistrationError::new("RegQueryValueExW", "reported size exceeds buffer")
    })?;
    let text = decode_utf16_bytes(bytes)
        .ok_or_else(|| RegistrationError::new("RegQueryValueExW", "invalid UTF-16 data"))?;
    Ok(Some(PathBuf::from(text)))
}

pub(super) fn decode_utf16_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16(&units[..end]).ok()
}
