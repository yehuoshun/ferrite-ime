use std::path::{Path, PathBuf};

/// Environment variable overriding the per-user data directory.
pub const DATA_DIR_ENV: &str = "FERRITE_IME_DATA_DIR";
/// File name of the local configuration inside the data directory.
pub const CONFIG_FILE_NAME: &str = "config.conf";
/// File name of the local learning data inside the data directory.
pub const LEARNING_FILE_NAME: &str = "learning.tsv";
/// Default file name of the optional user dictionary inside the data directory.
pub const DICTIONARY_FILE_NAME: &str = "dictionary.tsv";

/// Resolves the per-user data directory.
///
/// Lookup order: `FERRITE_IME_DATA_DIR`, then `%LOCALAPPDATA%\FerriteIme` on
/// Windows, then `~/.ferrite-ime`, and finally `./.ferrite-ime` when no home
/// directory can be determined.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV).filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
            return PathBuf::from(local).join("FerriteIme");
        }
    }
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|value| !value.is_empty())
    {
        return PathBuf::from(home).join(".ferrite-ime");
    }
    PathBuf::from(".ferrite-ime")
}

/// Path of the local configuration file inside `dir`.
pub fn config_path(dir: impl AsRef<Path>) -> PathBuf {
    dir.as_ref().join(CONFIG_FILE_NAME)
}

/// Path of the local learning data file inside `dir`.
pub fn learning_path(dir: impl AsRef<Path>) -> PathBuf {
    dir.as_ref().join(LEARNING_FILE_NAME)
}

/// Resolves the configured dictionary path: relative paths live in `dir`,
/// absolute paths are used as configured.
pub fn resolve_dictionary_path(dir: impl AsRef<Path>, configured: &str) -> PathBuf {
    let path = Path::new(configured);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.as_ref().join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        config_path, learning_path, resolve_dictionary_path, CONFIG_FILE_NAME,
        DICTIONARY_FILE_NAME, LEARNING_FILE_NAME,
    };

    #[test]
    fn builds_data_file_paths() {
        let dir = std::path::Path::new("data-root");
        assert_eq!(config_path(dir), dir.join(CONFIG_FILE_NAME));
        assert_eq!(learning_path(dir), dir.join(LEARNING_FILE_NAME));
        assert_eq!(
            resolve_dictionary_path(dir, DICTIONARY_FILE_NAME),
            dir.join(DICTIONARY_FILE_NAME)
        );
        let absolute = if cfg!(windows) {
            "C:\\ferrite\\custom.tsv"
        } else {
            "/ferrite/custom.tsv"
        };
        assert_eq!(
            resolve_dictionary_path(dir, absolute),
            std::path::PathBuf::from(absolute)
        );
    }
}
