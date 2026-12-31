//! 安装、卸载、状态查询与本地数据清除的公共实现。
//!
//! 目录约定：安装目录默认 `%LOCALAPPDATA%\Programs\FerriteIme`（可用
//! `FERRITE_IME_INSTALL_DIR` 覆盖），用户数据目录沿用
//! [`ferrite_config::data_dir`]。卸载只删除安装目录内的文件，永远不动
//! 用户配置、词库与学习数据；清除用户数据必须显式调用 `purge-data`。

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use ferrite_config::data_dir;

mod manifest;
mod operations;
mod payload;

pub use manifest::InstallManifest;
pub use operations::{
    install, purge_data, status, uninstall, InstallOutcome, PurgePlan, StatusReport,
    UninstallOutcome,
};

/// 环境变量：覆盖安装目录。
pub const INSTALL_DIR_ENV: &str = "FERRITE_IME_INSTALL_DIR";
/// 安装目录清单文件名。
pub const MANIFEST_FILE_NAME: &str = "install-manifest.txt";
/// 文本服务 DLL 文件名。
pub const DLL_FILE_NAME: &str = "ferrite_tsf_windows.dll";
/// 注册助手可执行文件名。
pub const REGISTER_HELPER_NAME: &str = "ferrite-ime-register.exe";
/// 安装器可执行文件名（自身）。
pub const INSTALLER_NAME: &str = "ferrite-ime-install.exe";
/// 清除用户数据时必须显式传 `--yes`，否则按 `PurgeRefused` 拒绝。
pub const PURGE_CONFIRM_FLAG: &str = "--yes";

/// 安装/卸载/清除过程中的错误。
#[derive(Debug)]
pub enum InstallerError {
    /// 带路径上下文的文件系统错误。
    Io(PathBuf, io::Error),
    /// 打包目录缺少必需的载荷文件。
    MissingPayload(PathBuf),
    /// 安装目录没有清单，未安装。
    NotInstalled(PathBuf),
    /// 清单存在但内容无法解析。
    ManifestCorrupt(PathBuf, String),
    /// TSF 注册或反注册失败。
    Registration(String),
    /// 清除用户数据时缺少显式确认。
    PurgeRefused(PathBuf),
}

impl fmt::Display for InstallerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, error) => write!(formatter, "文件操作失败 {}: {error}", path.display()),
            Self::MissingPayload(path) => {
                write!(formatter, "打包目录缺少必需文件: {}", path.display())
            }
            Self::NotInstalled(path) => write!(
                formatter,
                "目录 {} 中没有 {}，视为未安装",
                path.display(),
                MANIFEST_FILE_NAME
            ),
            Self::ManifestCorrupt(path, reason) => {
                write!(formatter, "清单损坏 {}: {reason}", path.display())
            }
            Self::Registration(reason) => write!(formatter, "TSF 注册操作失败: {reason}"),
            Self::PurgeRefused(path) => write!(
                formatter,
                "清除用户数据 {path} 需要显式确认：加 {PURGE_CONFIRM_FLAG} 重试",
                path = path.display()
            ),
        }
    }
}

impl std::error::Error for InstallerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(_, error) => Some(error),
            _ => None,
        }
    }
}

/// 解析安装目录：`FERRITE_IME_INSTALL_DIR` 优先，否则
/// `%LOCALAPPDATA%\Programs\FerriteIme`（per-user，写文件不需要管理员）。
pub fn install_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(INSTALL_DIR_ENV).filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        let mut path = PathBuf::from(local);
        path.push("Programs");
        path.push("FerriteIme");
        return path;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// 用户数据目录（沿用 `ferrite-config` 的约定，供 CLI 展示与清除）。
pub fn user_data_dir() -> PathBuf {
    data_dir()
}

/// `path` 是否是当前正在运行的安装器自身。
pub fn is_running_installer(path: &Path) -> bool {
    match (std::env::current_exe(), std::fs::canonicalize(path)) {
        (Ok(self_exe), Ok(target)) => std::fs::canonicalize(&self_exe)
            .map(|resolved| resolved == target)
            .unwrap_or(false),
        _ => false,
    }
}
