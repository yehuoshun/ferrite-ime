use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ferrite_config::{learning_path, Config, Theme};
use ferrite_core::LearningStore;
use ferrite_tsf::{AdapterEffect, CandidateItem, InputMode, KeyEvent};

use super::{HostError, HostLifecycle, HostRuntime, RuntimeLoadError, TextServiceContext, TsfHost};

#[derive(Debug, Default, PartialEq, Eq)]
struct FakeContext {
    composition: String,
    candidates: Vec<CandidateItem>,
    committed: Vec<String>,
    mode: Option<InputMode>,
}

impl TextServiceContext for FakeContext {
    fn update_composition(&mut self, text: &str, candidates: &[CandidateItem]) {
        self.composition = text.to_owned();
        self.candidates = candidates.to_vec();
    }

    fn clear_composition(&mut self) {
        self.composition.clear();
        self.candidates.clear();
    }

    fn commit_text(&mut self, text: &str) {
        self.committed.push(text.to_owned());
    }

    fn mode_changed(&mut self, mode: InputMode) {
        self.mode = Some(mode);
    }
}

fn focused_host() -> TsfHost<FakeContext> {
    let mut host = TsfHost::new(FakeContext::default(), 5);
    host.register().expect("created hosts register");
    host.focus().expect("registered hosts focus");
    host
}

fn test_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time is after epoch")
        .as_nanos();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("tmp")
        .join(format!(
            "ferrite-tsf-host-test-{}-{name}-{nanos}",
            std::process::id()
        ));
    fs::create_dir_all(&dir).expect("test dir created");
    dir
}

fn cleanup(dir: &Path) {
    fs::remove_dir_all(dir).expect("test dir removed");
}

fn focused_runtime_host(runtime: &HostRuntime) -> TsfHost<FakeContext> {
    let mut host = TsfHost::with_runtime(FakeContext::default(), runtime);
    host.register().expect("created hosts register");
    host.focus().expect("registered hosts focus");
    host
}

fn type_text(host: &mut TsfHost<FakeContext>, text: &str) {
    for character in text.chars() {
        host.handle_key(KeyEvent::Character(character))
            .expect("focused host accepts keys");
    }
}

#[test]
fn lifecycle_blocks_keys_until_context_is_focused() {
    let mut host = TsfHost::new(FakeContext::default(), 5);
    assert_eq!(host.lifecycle(), HostLifecycle::Created);
    assert_eq!(
        host.handle_key(KeyEvent::Character('n')),
        Err(HostError::NotFocused)
    );
    host.register().expect("created hosts register");
    assert_eq!(host.lifecycle(), HostLifecycle::Registered);
    host.focus().expect("registered hosts focus");
    assert!(host.handle_key(KeyEvent::Character('n')).is_ok());
}

#[test]
fn host_applies_nihao_commit_to_text_context() {
    let mut host = focused_host();
    for character in "nihao".chars() {
        host.handle_key(KeyEvent::Character(character))
            .expect("focused host accepts keys");
    }
    let result = host
        .handle_key(KeyEvent::Digit(1))
        .expect("candidate selection succeeds");
    assert!(result.consumed);
    assert_eq!(host.context().committed, vec!["你好"]);
    assert!(host.context().composition.is_empty());
}

#[test]
fn suspend_clears_composition_and_requires_refocus() {
    let mut host = focused_host();
    host.handle_key(KeyEvent::Character('n'))
        .expect("focused host accepts keys");
    host.suspend().expect("focused host suspends");
    assert_eq!(host.lifecycle(), HostLifecycle::Suspended);
    assert!(host.context().composition.is_empty());
    assert_eq!(
        host.handle_key(KeyEvent::Character('i')),
        Err(HostError::NotFocused)
    );
}

#[test]
fn shift_forwards_mode_change_and_clears_context() {
    let mut host = focused_host();
    host.handle_key(KeyEvent::Character('n'))
        .expect("focused host accepts keys");
    host.handle_key(KeyEvent::Shift)
        .expect("focused host accepts mode changes");
    assert_eq!(host.context().mode, Some(InputMode::English));
    assert!(host.context().composition.is_empty());
}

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
