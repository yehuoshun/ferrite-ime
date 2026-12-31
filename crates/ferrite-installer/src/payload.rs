//! 打包目录中的载荷文件清单与复制规则。

use std::fs;
use std::path::{Path, PathBuf};

use crate::{InstallerError, DLL_FILE_NAME, REGISTER_HELPER_NAME};

/// 必须存在的载荷；缺任何一个直接拒绝安装。
pub const REQUIRED_PAYLOAD: [&str; 2] = [DLL_FILE_NAME, REGISTER_HELPER_NAME];

/// 可选载荷：存在就一并复制（安装包里通常都有）。
pub const OPTIONAL_PAYLOAD: [&str; 3] = ["README.md", "README_EN.md", INSTALLER_FILE_NAME];
/// 可选的许可原文目录，整体复制到安装目录 `licenses/`。
pub const LICENSES_DIR_NAME: &str = "licenses";
/// 安装器自身文件名（运行中无法覆盖自己时跳过）。
pub const INSTALLER_FILE_NAME: &str = "ferrite-ime-install.exe";

/// 校验打包目录里的必需文件，返回将要复制的 (源, 相对目标) 列表。
pub fn collect_payload(package_dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, InstallerError> {
    let mut plan = Vec::new();
    for name in REQUIRED_PAYLOAD {
        let source = package_dir.join(name);
        if !source.is_file() {
            return Err(InstallerError::MissingPayload(source));
        }
        plan.push((source, PathBuf::from(name)));
    }
    for name in OPTIONAL_PAYLOAD {
        let source = package_dir.join(name);
        if source.is_file() {
            plan.push((source, PathBuf::from(name)));
        }
    }
    let licenses = package_dir.join(LICENSES_DIR_NAME);
    if licenses.is_dir() {
        collect_licenses(&licenses, LICENSES_DIR_NAME, &mut plan)?;
    }
    Ok(plan)
}

/// 递归收集许可目录下的普通文件，保持相对层级。
fn collect_licenses(
    dir: &Path,
    prefix: &str,
    plan: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<(), InstallerError> {
    let entries =
        fs::read_dir(dir).map_err(|error| InstallerError::Io(dir.to_path_buf(), error))?;
    for entry in entries {
        let entry = entry.map_err(|error| InstallerError::Io(dir.to_path_buf(), error))?;
        let path = entry.path();
        let name = entry.file_name();
        let relative = Path::new(prefix).join(&name);
        if path.is_dir() {
            collect_licenses(&path, &relative.to_string_lossy(), plan)?;
        } else {
            plan.push((path, relative));
        }
    }
    Ok(())
}

/// 复制一个载荷文件，父目录不存在时先创建。
pub fn copy_payload(source: &Path, target: &Path) -> Result<(), InstallerError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| InstallerError::Io(parent.to_path_buf(), error))?;
    }
    fs::copy(source, target).map_err(|error| InstallerError::Io(target.to_path_buf(), error))?;
    Ok(())
}

#[cfg(test)]
mod tests;
