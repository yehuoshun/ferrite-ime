use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use windows::Win32::UI::Shell::IsUserAnAdmin;

use super::RegistrationError;

const IMAGE_FILE_MACHINE_I386: u16 = 0x014C;
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_FILE_MACHINE_ARM64: u16 = 0xAA64;
const IMAGE_FILE_DLL: u16 = 0x2000;
const PE_HEADER_PREFIX: usize = 4096;

/// 当前进程是否运行在提升后的管理员令牌下（UAC 拆分令牌下普通管理员返回 false）。
pub fn is_elevated() -> bool {
    // SAFETY: IsUserAnAdmin takes no arguments and has no preconditions; it only reports the current token state.
    unsafe { IsUserAnAdmin().as_bool() }
}

/// TSF 语言配置注册写 HKLM，非管理员直接给出可操作的错误而不是底层 HRESULT。
pub(super) fn ensure_elevated() -> Result<(), RegistrationError> {
    if is_elevated() {
        return Ok(());
    }
    Err(RegistrationError::elevation(
        "administrator privileges are required (TSF registration writes HKLM\\SOFTWARE\\Microsoft\\CTF\\TIP); rerun from an elevated PowerShell",
    ))
}

/// 解析绝对路径、确认是文件、要求带 `IMAGE_FILE_DLL` 标志，并检查 PE 架构与当前助手一致。
pub(super) fn validate_dll(dll_path: &Path) -> Result<PathBuf, RegistrationError> {
    let dll_path = std::path::absolute(dll_path)
        .map_err(|error| RegistrationError::new("resolve DLL path", error.to_string()))?;
    let metadata = std::fs::metadata(&dll_path).map_err(|error| {
        RegistrationError::new("validate DLL", format!("{}: {error}", dll_path.display()))
    })?;
    if !metadata.is_file() {
        return Err(RegistrationError::new(
            "validate DLL",
            format!("{} is not a file", dll_path.display()),
        ));
    }
    let machine = read_pe_machine(&dll_path)?;
    if let Some(expected) = expected_machine() {
        if machine != expected {
            return Err(RegistrationError::new(
                "validate DLL",
                format!(
                    "{} targets PE machine 0x{machine:04X} but this helper is {} (0x{expected:04X}); build a matching DLL",
                    dll_path.display(),
                    std::env::consts::ARCH
                ),
            ));
        }
    }
    Ok(dll_path)
}

fn expected_machine() -> Option<u16> {
    if cfg!(target_arch = "x86_64") {
        Some(IMAGE_FILE_MACHINE_AMD64)
    } else if cfg!(target_arch = "x86") {
        Some(IMAGE_FILE_MACHINE_I386)
    } else if cfg!(target_arch = "aarch64") {
        Some(IMAGE_FILE_MACHINE_ARM64)
    } else {
        None
    }
}

fn read_pe_machine(path: &Path) -> Result<u16, RegistrationError> {
    let mut file = File::open(path).map_err(|error| {
        RegistrationError::new(
            "validate DLL",
            format!("cannot open {}: {error}", path.display()),
        )
    })?;
    let mut header = [0u8; PE_HEADER_PREFIX];
    let mut size = 0;
    while size < header.len() {
        let read = file.read(&mut header[size..]).map_err(|error| {
            RegistrationError::new(
                "validate DLL",
                format!("cannot read {}: {error}", path.display()),
            )
        })?;
        if read == 0 {
            break;
        }
        size += read;
    }
    parse_pe_machine(&header[..size]).map_err(|detail| {
        RegistrationError::new("validate DLL", format!("{}: {detail}", path.display()))
    })
}

fn parse_pe_machine(header: &[u8]) -> Result<u16, String> {
    if header.len() < 64 || &header[..2] != b"MZ" {
        return Err("not a PE file (missing MZ header)".to_owned());
    }
    let pe_offset = u32::from_le_bytes(header[0x3C..0x40].try_into().expect("4 bytes")) as usize;
    let header_end = pe_offset
        .checked_add(24)
        .ok_or_else(|| "invalid PE header offset".to_owned())?;
    if header_end > header.len() {
        return Err("invalid PE header offset".to_owned());
    }
    if &header[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return Err("not a PE file (missing PE signature)".to_owned());
    }
    let machine = u16::from_le_bytes([header[pe_offset + 4], header[pe_offset + 5]]);
    let characteristics = u16::from_le_bytes([header[pe_offset + 22], header[pe_offset + 23]]);
    if characteristics & IMAGE_FILE_DLL == 0 {
        return Err("PE file is not a DLL (IMAGE_FILE_DLL is not set)".to_owned());
    }
    Ok(machine)
}

#[cfg(test)]
mod tests {
    use super::{
        expected_machine, parse_pe_machine, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_I386,
    };

    fn pe_bytes(machine: u16, characteristics: u16) -> Vec<u8> {
        let mut data = vec![0u8; 128];
        data[..2].copy_from_slice(b"MZ");
        data[0x3C..0x40].copy_from_slice(&64u32.to_le_bytes());
        data[64..68].copy_from_slice(b"PE\0\0");
        data[68..70].copy_from_slice(&machine.to_le_bytes());
        data[64 + 22..64 + 24].copy_from_slice(&characteristics.to_le_bytes());
        data
    }

    #[test]
    fn parses_dll_machine_and_dll_flag() {
        let header = pe_bytes(IMAGE_FILE_MACHINE_AMD64, 0x2000);
        assert_eq!(parse_pe_machine(&header), Ok(IMAGE_FILE_MACHINE_AMD64));
    }

    #[test]
    fn rejects_non_pe_and_non_dll_files() {
        assert!(parse_pe_machine(b"hello").unwrap_err().contains("MZ"));
        let mut header = pe_bytes(IMAGE_FILE_MACHINE_I386, 0);
        assert!(parse_pe_machine(&header).unwrap_err().contains("DLL"));
        header[64..68].copy_from_slice(b"NOPE");
        assert!(parse_pe_machine(&header)
            .unwrap_err()
            .contains("PE signature"));
    }

    #[test]
    fn rejects_out_of_range_pe_offset() {
        let mut header = pe_bytes(IMAGE_FILE_MACHINE_I386, 0x2000);
        header[0x3C..0x40].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        assert!(parse_pe_machine(&header)
            .unwrap_err()
            .contains("PE header offset"));
    }

    #[test]
    fn expected_machine_matches_helper_architecture() {
        #[cfg(target_arch = "x86_64")]
        assert_eq!(expected_machine(), Some(IMAGE_FILE_MACHINE_AMD64));
        #[cfg(target_arch = "x86")]
        assert_eq!(expected_machine(), Some(IMAGE_FILE_MACHINE_I386));
    }
}
