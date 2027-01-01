//! 安装清单：记录版本与已复制的文件，卸载时按它删除。

use std::fs;
use std::path::{Path, PathBuf};

use crate::{InstallerError, MANIFEST_FILE_NAME};

/// 一次安装写入的清单。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallManifest {
    /// 安装时构建的 crate 版本。
    pub version: String,
    /// 相对安装目录的已复制文件列表（不含清单自身）。
    pub files: Vec<PathBuf>,
}

impl InstallManifest {
    /// 用当前 crate 版本与文件列表构造清单。
    pub fn new(files: Vec<PathBuf>) -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            files,
        }
    }

    /// 序列化为 `key=value` 头 + 每行一个相对路径的文本清单。
    pub fn render(&self) -> String {
        let mut text = String::new();
        text.push_str("manifest_version=1\n");
        text.push_str(&format!("version={}\n", self.version));
        for file in &self.files {
            text.push_str(&format!("{}\n", file.to_string_lossy().replace('\\', "/")));
        }
        text
    }

    /// 解析清单文本；`key=value` 行读键，其余行按相对路径读文件条目。
    pub fn parse(text: &str, install_dir: &Path) -> Result<Self, InstallerError> {
        let manifest_path = install_dir.join(MANIFEST_FILE_NAME);
        let mut version = None;
        let mut files = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(value) = line.strip_prefix("version=") {
                version = Some(value.to_owned());
            } else if line.starts_with("manifest_version=") {
                // 目前只有 1；未知版本由文件条目缺失自然暴露。
            } else {
                let relative = PathBuf::from(line.replace('/', "\\"));
                if is_path_escape(&relative) {
                    return Err(InstallerError::ManifestCorrupt(
                        manifest_path,
                        format!("第 {number} 行不是合法的相对路径: {line}"),
                    ));
                }
                files.push(relative);
            }
        }
        let version = version.ok_or_else(|| {
            InstallerError::ManifestCorrupt(manifest_path, "缺少 version= 行".to_owned())
        })?;
        Ok(Self { version, files })
    }

    /// 清单文件路径。
    pub fn path(install_dir: &Path) -> PathBuf {
        install_dir.join(MANIFEST_FILE_NAME)
    }

    /// 读取并解析安装目录中的清单；目录没有清单时返回 `NotInstalled`。
    pub fn load(install_dir: &Path) -> Result<Self, InstallerError> {
        let path = Self::path(install_dir);
        let text = fs::read_to_string(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                InstallerError::NotInstalled(install_dir.to_path_buf())
            } else {
                InstallerError::Io(path.clone(), error)
            }
        })?;
        Self::parse(&text, install_dir)
    }

    /// 把清单写入安装目录（原子性由调用方保证：安装最后一步写它）。
    pub fn save(&self, install_dir: &Path) -> Result<(), InstallerError> {
        let path = Self::path(install_dir);
        fs::write(&path, self.render()).map_err(|error| InstallerError::Io(path.clone(), error))
    }
}

/// 拒绝 `..`、带根路径或带盘符前缀的路径片段，防止被改写的清单指到安装目录之外。
///
/// Windows 上 `\Users\x` 只有 `RootDir`、`C:x` 只有 `Prefix`，两者 `is_absolute()`
/// 都是 `false`，但 `target.join(...)` 会解析到安装目录之外，因此必须按组件逐一拒绝。
fn is_path_escape(relative: &Path) -> bool {
    relative.components().any(|component| {
        matches!(
            component,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    })
}

#[cfg(test)]
mod tests;
