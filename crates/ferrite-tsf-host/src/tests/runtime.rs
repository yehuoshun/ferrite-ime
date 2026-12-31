use std::fs;

use ferrite_config::{learning_path, Config, Theme};
use ferrite_core::LearningStore;
use ferrite_tsf::{AdapterEffect, CandidateItem, KeyEvent};

use super::{
    cleanup, focused_runtime_host, test_dir, type_text, FakeContext, HostRuntime, TsfHost,
};
use crate::RuntimeLoadError;

#[test]
fn runtime_load_reads_config_and_learning() {
    let dir = test_dir("runtime-load");
    let config = Config {
        candidate_count: 2,
        theme: Theme::Dark,
        ..Config::default()
    };
    config.save(&dir).expect("config saves");
    let mut learning = LearningStore::new();
    learning.record("你号");
    learning.record("你号");
    learning.save(learning_path(&dir)).expect("learning saves");

    let runtime = HostRuntime::load(&dir).expect("runtime loads");
    assert_eq!(runtime.candidate_limit(), 2);
    assert_eq!(runtime.config().theme, Theme::Dark);
    assert_eq!(runtime.learning().frequency("你号"), 2);
    assert_eq!(runtime.learning_path(), learning_path(&dir));
    assert_eq!(runtime.load_warning(), None);
    cleanup(&dir);
}

#[test]
fn runtime_missing_files_load_defaults() {
    let dir = test_dir("runtime-missing");
    let runtime = HostRuntime::load(&dir).expect("missing files load defaults");
    assert_eq!(runtime.candidate_limit(), 5);
    assert_eq!(runtime.learning().frequency("你好"), 0);
    assert_eq!(runtime.load_warning(), None);
    cleanup(&dir);
}

#[test]
fn runtime_reports_invalid_files_and_load_or_default_records_warning() {
    let dir = test_dir("runtime-invalid-config");
    fs::write(dir.join("config.conf"), "candidate_count=99\n").expect("invalid config written");
    assert!(matches!(
        HostRuntime::load(&dir),
        Err(RuntimeLoadError::Config(_))
    ));
    let runtime = HostRuntime::load_or_default(&dir);
    assert_eq!(runtime.candidate_limit(), 5);
    assert!(runtime.load_warning().is_some());
    cleanup(&dir);

    let dir = test_dir("runtime-invalid-learning");
    Config {
        candidate_count: 2,
        ..Config::default()
    }
    .save(&dir)
    .expect("valid config saves");
    fs::write(learning_path(&dir), "broken-line\n").expect("invalid learning written");
    assert!(matches!(
        HostRuntime::load(&dir),
        Err(RuntimeLoadError::Learning(_))
    ));
    let runtime = HostRuntime::load_or_default(&dir);
    assert_eq!(runtime.candidate_limit(), 2, "学习文件损坏不应丢掉有效配置");
    assert_eq!(runtime.learning().frequency("你好"), 0);
    assert!(runtime.load_warning().is_some());
    cleanup(&dir);
}

#[test]
fn host_with_runtime_applies_configured_limit_and_learning() {
    let dir = test_dir("host-runtime");
    Config {
        candidate_count: 1,
        ..Config::default()
    }
    .save(&dir)
    .expect("config saves");
    let mut learning = LearningStore::new();
    for _ in 0..3 {
        learning.record("你号");
    }
    learning.save(learning_path(&dir)).expect("learning saves");

    let runtime = HostRuntime::load(&dir).expect("runtime loads");
    let mut host = focused_runtime_host(&runtime);
    assert_eq!(host.config().candidate_count, 1);
    type_text(&mut host, "nihao");
    assert_eq!(
        host.context().candidates,
        vec![CandidateItem {
            index: 1,
            text: "你号".to_owned(),
        }]
    );
    let result = host
        .handle_key(KeyEvent::Digit(1))
        .expect("candidate selection succeeds");
    assert_eq!(result.effect, AdapterEffect::Commit("你号".to_owned()));
    assert_eq!(host.learning_error(), None);
    assert_eq!(
        LearningStore::load(learning_path(&dir))
            .expect("learning reloads")
            .frequency("你号"),
        4
    );
    cleanup(&dir);
}

#[test]
fn selecting_candidate_persists_learning_for_next_host() {
    let dir = test_dir("host-persist");
    let runtime = HostRuntime::load_or_default(&dir);
    let mut host = focused_runtime_host(&runtime);
    type_text(&mut host, "nihao");
    let result = host
        .handle_key(KeyEvent::Digit(1))
        .expect("candidate selection succeeds");
    assert_eq!(result.effect, AdapterEffect::Commit("你好".to_owned()));
    assert_eq!(host.learning_error(), None);
    assert_eq!(
        LearningStore::load(learning_path(&dir))
            .expect("learning reloads")
            .frequency("你好"),
        1
    );
    cleanup(&dir);
}

#[test]
fn failed_learning_save_keeps_the_commit_and_reports_the_error() {
    let dir = test_dir("host-save-error");
    let runtime = HostRuntime::default_at(&dir);
    fs::create_dir_all(learning_path(&dir)).expect("blocking directory created");
    let mut host = focused_runtime_host(&runtime);
    type_text(&mut host, "nihao");
    let result = host
        .handle_key(KeyEvent::Digit(1))
        .expect("candidate selection succeeds");
    assert_eq!(result.effect, AdapterEffect::Commit("你好".to_owned()));
    assert_eq!(host.context().committed, vec!["你好"]);
    assert!(host.learning_error().is_some());
    cleanup(&dir);
}

#[test]
fn host_with_runtime_exposes_load_warning() {
    let dir = test_dir("host-warning");
    fs::write(learning_path(&dir), "broken-line\n").expect("invalid learning written");
    let runtime = HostRuntime::load_or_default(&dir);
    let host = TsfHost::with_runtime(FakeContext::default(), &runtime);
    assert!(host.runtime_warning().is_some());
    cleanup(&dir);
}
