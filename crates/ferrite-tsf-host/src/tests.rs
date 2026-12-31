use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ferrite_tsf::{CandidateItem, InputMode, KeyEvent};

use super::{HostError, HostLifecycle, HostRuntime, TextServiceContext, TsfHost};

mod runtime;

#[derive(Debug, Default, PartialEq, Eq)]
struct FakeContext {
    composition: String,
    candidates: Vec<CandidateItem>,
    page: usize,
    page_count: usize,
    highlighted: usize,
    committed: Vec<String>,
    mode: Option<InputMode>,
}

impl TextServiceContext for FakeContext {
    fn update_composition(
        &mut self,
        text: &str,
        candidates: &[CandidateItem],
        page: usize,
        page_count: usize,
        highlighted: usize,
    ) {
        self.composition = text.to_owned();
        self.candidates = candidates.to_vec();
        self.page = page;
        self.page_count = page_count;
        self.highlighted = highlighted;
    }

    fn clear_composition(&mut self) {
        self.composition.clear();
        self.candidates.clear();
        self.page = 0;
        self.page_count = 0;
        self.highlighted = 0;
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
fn host_forwards_page_metadata_after_page_down() {
    let mut host = TsfHost::new(FakeContext::default(), 1);
    host.register().expect("created hosts register");
    host.focus().expect("registered hosts focus");
    type_text(&mut host, "jinri");
    assert_eq!(host.context().page, 1);
    assert_eq!(host.context().page_count, 2);
    assert_eq!(host.context().candidates[0].text, "今日");

    let result = host
        .handle_key(KeyEvent::PageDown)
        .expect("focused host accepts page keys");
    assert!(result.consumed);
    assert_eq!(host.context().page, 2);
    assert_eq!(host.context().page_count, 2);
    assert_eq!(host.context().candidates[0].text, "近日");
    assert_eq!(host.context().candidates[0].index, 1);
}
