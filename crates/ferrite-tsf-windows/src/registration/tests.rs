use super::describe_text_service;
use super::registry_keys::{clsid_key_path, decode_utf16_bytes, wide};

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
