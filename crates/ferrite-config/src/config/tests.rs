use std::fs;
use std::path::{Path, PathBuf};

use super::{Config, ConfigError, Shortcuts, Theme, DEFAULT_CANDIDATE_COUNT};
use crate::paths::DICTIONARY_FILE_NAME;

fn temp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("tmp")
        .join(format!("ferrite-config-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn defaults_cover_documented_values() {
    let config = Config::default();
    assert_eq!(config.candidate_count, DEFAULT_CANDIDATE_COUNT);
    assert_eq!(config.theme, Theme::System);
    assert_eq!(config.dictionary_file, DICTIONARY_FILE_NAME);
    assert_eq!(config.shortcuts, Shortcuts::default());
    assert!(config.validate().is_ok());
}

#[test]
fn missing_file_loads_defaults() {
    let dir = temp_dir("missing");
    assert_eq!(
        Config::load(&dir).expect("missing config loads"),
        Config::default()
    );
}

#[test]
fn save_and_load_roundtrip() {
    let dir = temp_dir("roundtrip");
    let config = Config {
        candidate_count: 7,
        theme: Theme::Dark,
        dictionary_file: "my-dict.tsv".to_owned(),
        shortcuts: Shortcuts {
            toggle_mode: "shift".to_owned(),
            prev_page: "pageup".to_owned(),
            next_page: "pagedown".to_owned(),
        },
    };
    config.save(&dir).expect("config saves");
    assert_eq!(Config::load(&dir).expect("config loads"), config);
    fs::remove_dir_all(&dir).expect("temp dir removed");
}

#[test]
fn parses_comments_and_custom_values() {
    let config = Config::from_text(
        "# local config\nversion=1\ncandidate_count=9\ntheme=Light\ndictionary_file=my-dict.tsv\nprev_page=comma\n",
    )
    .expect("config parses");
    assert_eq!(config.candidate_count, 9);
    assert_eq!(config.theme, Theme::Light);
    assert_eq!(config.dictionary_file, "my-dict.tsv");
    assert_eq!(config.shortcuts.prev_page, "comma");
    assert_eq!(config.shortcuts.toggle_mode, "shift");
}

#[test]
fn rejects_invalid_text() {
    let cases = [
        ("candidate_count=0\n", "range"),
        ("candidate_count=10\n", "range"),
        ("candidate_count=five\n", "parse"),
        ("theme=neon\n", "theme"),
        ("version=2\n", "version"),
        ("unknown_key=1\n", "unknown"),
        ("candidate_count\n", "line"),
        ("toggle_mode=\n", "shortcut"),
        ("prev_page=page up\n", "shortcut"),
        ("dictionary_file=\n", "dictionary_file"),
    ];
    for (text, label) in cases {
        assert!(
            Config::from_text(text).is_err(),
            "case {label} should be rejected: {text:?}"
        );
    }
}

#[test]
fn save_rejects_invalid_config() {
    let dir = temp_dir("invalid-save");
    let config = Config {
        candidate_count: 0,
        ..Config::default()
    };
    assert!(matches!(
        config.save(&dir),
        Err(ConfigError::InvalidValue { .. })
    ));
    assert!(!dir.exists());
}
