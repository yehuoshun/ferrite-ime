//! Local configuration and data-directory conventions for Ferrite IM.

mod config;
mod paths;

pub use config::{Config, ConfigError, Shortcuts, Theme};
pub use paths::{
    config_path, data_dir, learning_path, resolve_dictionary_path, CONFIG_FILE_NAME, DATA_DIR_ENV,
    DICTIONARY_FILE_NAME, LEARNING_FILE_NAME,
};
