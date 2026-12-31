use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use crate::paths::{config_path, DICTIONARY_FILE_NAME};

/// Default number of candidates shown per page.
pub const DEFAULT_CANDIDATE_COUNT: usize = 5;
/// Smallest supported number of candidates.
pub const MIN_CANDIDATE_COUNT: usize = 1;
/// Largest supported number of candidates (number keys 1-9).
pub const MAX_CANDIDATE_COUNT: usize = 9;

/// Candidate-window color theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

impl fmt::Display for Theme {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Configurable key bindings stored in the local configuration file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcuts {
    pub toggle_mode: String,
    pub prev_page: String,
    pub next_page: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            toggle_mode: "shift".to_owned(),
            prev_page: "pageup".to_owned(),
            next_page: "pagedown".to_owned(),
        }
    }
}

/// Local configuration persisted between runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub candidate_count: usize,
    pub theme: Theme,
    pub dictionary_file: String,
    pub shortcuts: Shortcuts,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            candidate_count: DEFAULT_CANDIDATE_COUNT,
            theme: Theme::System,
            dictionary_file: DICTIONARY_FILE_NAME.to_owned(),
            shortcuts: Shortcuts::default(),
        }
    }
}

/// Errors reported while loading, validating or saving configuration.
#[derive(Debug)]
pub enum ConfigError {
    Io(io::Error),
    InvalidLine { line: usize, reason: String },
    InvalidValue { key: String, reason: String },
    UnknownKey { key: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "config I/O error: {error}"),
            Self::InvalidLine { line, reason } => {
                write!(formatter, "invalid config line {line}: {reason}")
            }
            Self::InvalidValue { key, reason } => {
                write!(formatter, "invalid config value for {key}: {reason}")
            }
            Self::UnknownKey { key } => write!(formatter, "unknown config key: {key}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<io::Error> for ConfigError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl Config {
    /// Loads `config.conf` from `dir`; a missing file returns the defaults.
    pub fn load(dir: impl AsRef<Path>) -> Result<Self, ConfigError> {
        match fs::read_to_string(config_path(dir)) {
            Ok(text) => Self::from_text(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(ConfigError::Io(error)),
        }
    }

    /// Validates and writes `config.conf` into `dir`.
    pub fn save(&self, dir: impl AsRef<Path>) -> Result<(), ConfigError> {
        self.validate()?;
        let dir = dir.as_ref();
        fs::create_dir_all(dir)?;
        let target = config_path(dir);
        let temp_path = target.with_extension("conf.tmp");
        fs::write(&temp_path, self.to_text())?;
        fs::rename(temp_path, target)?;
        Ok(())
    }

    /// Parses `key=value` configuration text.
    pub fn from_text(text: &str) -> Result<Self, ConfigError> {
        let mut config = Self::default();
        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(ConfigError::InvalidLine {
                    line: line_number,
                    reason: "expected key=value".to_owned(),
                });
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "version" => {
                    if value != "1" {
                        return Err(ConfigError::InvalidValue {
                            key: key.to_owned(),
                            reason: format!("unsupported version {value:?}"),
                        });
                    }
                }
                "candidate_count" => {
                    config.candidate_count =
                        value.parse().map_err(|_| ConfigError::InvalidValue {
                            key: key.to_owned(),
                            reason: format!("expected integer, got {value:?}"),
                        })?;
                }
                "theme" => {
                    config.theme =
                        Theme::parse(value).ok_or_else(|| ConfigError::InvalidValue {
                            key: key.to_owned(),
                            reason: format!("expected light, dark or system, got {value:?}"),
                        })?;
                }
                "dictionary_file" => config.dictionary_file = value.to_owned(),
                "toggle_mode" => config.shortcuts.toggle_mode = value.to_owned(),
                "prev_page" => config.shortcuts.prev_page = value.to_owned(),
                "next_page" => config.shortcuts.next_page = value.to_owned(),
                other => {
                    return Err(ConfigError::UnknownKey {
                        key: other.to_owned(),
                    });
                }
            }
        }
        config.validate()?;
        Ok(config)
    }

    /// Serializes the configuration into the canonical text format.
    pub fn to_text(&self) -> String {
        format!(
            "version=1\ncandidate_count={}\ntheme={}\ndictionary_file={}\ntoggle_mode={}\nprev_page={}\nnext_page={}\n",
            self.candidate_count,
            self.theme.as_str(),
            self.dictionary_file,
            self.shortcuts.toggle_mode,
            self.shortcuts.prev_page,
            self.shortcuts.next_page,
        )
    }

    /// Checks all fields are inside their supported ranges.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(MIN_CANDIDATE_COUNT..=MAX_CANDIDATE_COUNT).contains(&self.candidate_count) {
            return Err(ConfigError::InvalidValue {
                key: "candidate_count".to_owned(),
                reason: format!(
                    "expected {MIN_CANDIDATE_COUNT}..={MAX_CANDIDATE_COUNT}, got {}",
                    self.candidate_count
                ),
            });
        }
        validate_shortcut("toggle_mode", &self.shortcuts.toggle_mode)?;
        validate_shortcut("prev_page", &self.shortcuts.prev_page)?;
        validate_shortcut("next_page", &self.shortcuts.next_page)?;
        validate_dictionary_file(&self.dictionary_file)?;
        Ok(())
    }
}

fn validate_dictionary_file(value: &str) -> Result<(), ConfigError> {
    let valid = !value.is_empty() && value.len() <= 260 && !value.chars().any(char::is_control);
    if valid {
        Ok(())
    } else {
        Err(ConfigError::InvalidValue {
            key: "dictionary_file".to_owned(),
            reason: format!("expected 1-260 bytes without control characters, got {value:?}"),
        })
    }
}

fn validate_shortcut(key: &str, value: &str) -> Result<(), ConfigError> {
    let valid = !value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    if valid {
        Ok(())
    } else {
        Err(ConfigError::InvalidValue {
            key: key.to_owned(),
            reason: format!("expected 1-32 ASCII letters, digits, '-' or '_', got {value:?}"),
        })
    }
}

#[cfg(test)]
mod tests;
