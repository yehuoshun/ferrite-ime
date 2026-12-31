use super::describe_text_service;
use super::preflight;
use super::registry_keys::{clsid_key_path, decode_utf16_bytes, wide};
use super::RegistrationError;

#[test]
fn clsid_registry_path_uses_single_backslash_separators() {
    assert_eq!(
        clsid_key_path(),
        "Software\\Classes\\CLSID\\{8F3C2B7A-4D56-4E2F-9A1B-6C7D8E9F0A1B}"
    );
}

#[test]
fn wide_is_nul_terminated() {
    assert_eq!(wide("A中"), vec![0x41, 0x4E2D, 0]);
}

#[test]
fn decode_reads_utf16_until_the_first_nul() {
    let bytes = [0x41, 0, 0x42, 0, 0, 0, 0x43, 0];
    assert_eq!(decode_utf16_bytes(&bytes).as_deref(), Some("AB"));
    assert_eq!(decode_utf16_bytes(&[0, 1, 2]), None);
}

#[test]
fn describe_mentions_registration_identifiers() {
    let text = describe_text_service();
    assert!(text.contains("8F3C2B7A"));
    assert!(text.contains("0x0804"));
    assert!(text.contains("ferrite_tsf_windows.dll"));
}

#[test]
fn elevation_and_access_denied_errors_request_elevation() {
    let preflight = RegistrationError::elevation("administrator privileges are required");
    assert!(preflight.needs_elevation());
    assert!(!preflight.rolled_back());

    let access_denied = RegistrationError::new(
        "ITfInputProcessorProfiles::Register",
        "0x80070005: 拒绝访问。",
    );
    assert!(access_denied.needs_elevation());

    let win32_denied = RegistrationError::new("RegCreateKeyExW", "Win32 error 5");
    assert!(win32_denied.needs_elevation());

    let unrelated = RegistrationError::new("validate DLL", "Win32 error 53");
    assert!(!unrelated.needs_elevation());
}

#[test]
fn validate_dll_rejects_missing_and_non_dll_files() {
    let missing = preflight::validate_dll(std::path::Path::new("definitely-missing-ferrite.dll"))
        .expect_err("missing DLL must fail preflight");
    assert!(missing.to_string().contains("validate DLL"));

    let executable = std::env::current_exe().expect("test executable path");
    let not_dll = preflight::validate_dll(&executable).expect_err("an .exe is not a DLL");
    assert!(not_dll.to_string().contains("not a DLL"));
}
