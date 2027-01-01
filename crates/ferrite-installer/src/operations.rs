//! 安装、卸载、状态查询与用户数据清除的四个入口操作。

use std::fs;
use std::path::{Path, PathBuf};

use crate::manifest::InstallManifest;
use crate::payload::{collect_payload, copy_payload};
use crate::{is_running_installer, InstallerError};

/// 安装结果：安装目录与复制成功的相对文件列表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOutcome {
    pub install_dir: PathBuf,
    pub files: Vec<PathBuf>,
}

/// 卸载结果：安装目录与已删除的文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallOutcome {
    pub install_dir: PathBuf,
    pub removed: Vec<PathBuf>,
}

/// 状态查询结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReport {
    pub install_dir: PathBuf,
    pub data_dir: PathBuf,
    pub installed: bool,
    pub manifest_version: Option<String>,
    /// 清单里声明但磁盘上缺失的文件（非空说明安装损坏）。
    pub missing_files: Vec<PathBuf>,
    /// 当前 TSF 注册指向的 DLL 路径（未注册为 `None`）。
    pub registered_dll: Option<PathBuf>,
}

/// 清除用户数据的计划/执行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgePlan {
    pub data_dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub executed: bool,
}

/// 把打包目录的载荷复制到安装目录并写清单；不做 TSF 注册，
/// 注册由 `ferrite-ime-register register` 或 `scripts/install.ps1` 负责。
pub fn install(package_dir: &Path, target: &Path) -> Result<InstallOutcome, InstallerError> {
    let plan = collect_payload(package_dir)?;
    fs::create_dir_all(target).map_err(|error| InstallerError::Io(target.to_path_buf(), error))?;
    let mut copied = Vec::new();
    for (source, relative) in &plan {
        let destination = target.join(relative);
        if is_running_installer(&destination) {
            continue;
        }
        copy_payload(source, &target.join(relative))?;
        copied.push(relative.clone());
    }
    let manifest = InstallManifest::new(copied.clone());
    manifest.save(target)?;
    Ok(InstallOutcome {
        install_dir: target.to_path_buf(),
        files: copied,
    })
}

/// 反注册 TSF 并按清单删除安装目录内的文件；用户数据目录一律不动。
///
/// 反注册失败时直接返回错误且不删任何文件：注册表还指向安装目录里的 DLL，
/// 继续删会留下指向已删除 DLL 的 TSF 注册，调用方也会误以为卸载成功。
pub fn uninstall(target: &Path) -> Result<UninstallOutcome, InstallerError> {
    uninstall_with(target, unregister_text_service)
}

fn uninstall_with(
    target: &Path,
    unregister: impl FnOnce() -> Result<(), InstallerError>,
) -> Result<UninstallOutcome, InstallerError> {
    let manifest = InstallManifest::load(target)?;
    unregister()?;
    let removed = remove_installed_files(target, &manifest.files)?;
    let manifest_path = InstallManifest::path(target);
    fs::remove_file(&manifest_path)
        .map_err(|error| InstallerError::Io(manifest_path.clone(), error))?;
    remove_dir_if_empty(target)?;
    Ok(UninstallOutcome {
        install_dir: target.to_path_buf(),
        removed,
    })
}

/// 按相对路径列表删除安装目录内的文件；不存在的文件直接跳过。
fn remove_installed_files(
    target: &Path,
    files: &[PathBuf],
) -> Result<Vec<PathBuf>, InstallerError> {
    let mut removed = Vec::new();
    for relative in files {
        let path = target.join(relative);
        match fs::remove_file(&path) {
            Ok(()) => removed.push(relative.clone()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(InstallerError::Io(path, error)),
        }
    }
    Ok(removed)
}

/// 汇总安装目录、清单、文件完整性与 TSF 注册状态；未安装不算错误。
pub fn status(target: &Path) -> Result<StatusReport, InstallerError> {
    let manifest = InstallManifest::load(target).ok();
    let missing_files = match &manifest {
        Some(manifest) => manifest
            .files
            .iter()
            .filter(|relative| !target.join(relative).is_file())
            .cloned()
            .collect(),
        None => Vec::new(),
    };
    Ok(StatusReport {
        install_dir: target.to_path_buf(),
        data_dir: crate::user_data_dir(),
        installed: manifest.is_some(),
        manifest_version: manifest.as_ref().map(|manifest| manifest.version.clone()),
        missing_files,
        registered_dll: registered_dll_path().ok().flatten(),
    })
}

/// 列出将被清除的用户数据文件；`execute` 为假时只返回计划不删除。
///
/// 只处理 `ferrite-config` 约定的三个文件，绝不递归删除整个数据目录。
pub fn purge_data(data: &Path, execute: bool) -> Result<PurgePlan, InstallerError> {
    const PURGE_FILES: [&str; 3] = [
        ferrite_config::CONFIG_FILE_NAME,
        ferrite_config::LEARNING_FILE_NAME,
        ferrite_config::DICTIONARY_FILE_NAME,
    ];
    let files: Vec<PathBuf> = PURGE_FILES
        .iter()
        .map(|name| data.join(name))
        .filter(|path| path.is_file())
        .collect();
    if !execute {
        return Ok(PurgePlan {
            data_dir: data.to_path_buf(),
            files,
            executed: false,
        });
    }
    for path in &files {
        fs::remove_file(path).map_err(|error| InstallerError::Io(path.clone(), error))?;
    }
    Ok(PurgePlan {
        data_dir: data.to_path_buf(),
        files,
        executed: true,
    })
}

/// 目录空了就删掉它，还剩东西时保留现场。
fn remove_dir_if_empty(dir: &Path) -> Result<(), InstallerError> {
    let empty = fs::read_dir(dir)
        .map_err(|error| InstallerError::Io(dir.to_path_buf(), error))?
        .next()
        .is_none();
    if empty {
        fs::remove_dir(dir).map_err(|error| InstallerError::Io(dir.to_path_buf(), error))?;
    }
    Ok(())
}

/// 反注册当前 TSF 文本服务；失败返回带上下文的错误。
#[cfg(windows)]
fn unregister_text_service() -> Result<(), InstallerError> {
    ferrite_tsf_windows::registration::unregister_text_service()
        .map_err(|error| InstallerError::Registration(error.to_string()))
}

#[cfg(not(windows))]
fn unregister_text_service() -> Result<(), InstallerError> {
    Err(InstallerError::Registration(
        "TSF 注册只存在于 Windows".to_owned(),
    ))
}

/// 读取当前 TSF 注册表项指向的 DLL 路径。
#[cfg(windows)]
fn registered_dll_path() -> Result<Option<PathBuf>, InstallerError> {
    ferrite_tsf_windows::registration::registered_dll_path()
        .map_err(|error| InstallerError::Registration(error.to_string()))
}

#[cfg(not(windows))]
fn registered_dll_path() -> Result<Option<PathBuf>, InstallerError> {
    Ok(None)
}

#[cfg(test)]
mod tests;
