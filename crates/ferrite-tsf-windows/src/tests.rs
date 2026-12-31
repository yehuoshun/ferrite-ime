use super::{virtual_key, WindowsKeySink, WindowsSinkError};
use ferrite_tsf::{CandidateItem, InputMode};
use ferrite_tsf_host::TextServiceContext;

#[derive(Debug, Default, PartialEq, Eq)]
struct FakeContext {
    composition: String,
    candidates: Vec<CandidateItem>,
    page: usize,
    page_count: usize,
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
    ) {
        self.composition = text.to_owned();
        self.candidates = candidates.to_vec();
        self.page = page;
        self.page_count = page_count;
    }

    fn clear_composition(&mut self) {
        self.composition.clear();
        self.candidates.clear();
        self.page = 0;
        self.page_count = 0;
    }

    fn commit_text(&mut self, text: &str) {
        self.committed.push(text.to_owned());
    }

    fn mode_changed(&mut self, mode: InputMode) {
        self.mode = Some(mode);
    }
}

fn focused_sink() -> WindowsKeySink<FakeContext> {
    let mut sink = WindowsKeySink::new(FakeContext::default(), 5);
    sink.activate().expect("sink activates");
    sink.focus().expect("sink focuses");
    sink
}

#[test]
fn virtual_keys_map_to_expected_events_and_unknown_keys_are_rejected() {
    let mut sink = focused_sink();
    for virtual_key in [0x4e, 0x49, 0x48, 0x41, 0x4f] {
        sink.on_key_down(virtual_key).expect("letter is supported");
    }
    let result = sink
        .on_key_down(virtual_key::DIGIT_1)
        .expect("candidate key is supported");
    assert_eq!(
        result.effect,
        ferrite_tsf::AdapterEffect::Commit("你好".to_owned())
    );
    assert_eq!(sink.host().context().committed, vec!["你好"]);
    assert_eq!(
        sink.on_key_down(0x70),
        Err(WindowsSinkError::UnsupportedVirtualKey)
    );
}

#[test]
fn test_key_down_only_claims_supported_keys_when_focused() {
    let mut sink = WindowsKeySink::new(FakeContext::default(), 5);
    assert!(!sink.on_test_key_down(virtual_key::LETTER_A));
    sink.activate().expect("sink activates");
    sink.focus().expect("sink focuses");
    assert!(sink.on_test_key_down(virtual_key::LETTER_A));
    assert!(!sink.on_test_key_down(0x70));
}

#[test]
fn key_sink_with_runtime_applies_runtime_config_to_host() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("tmp")
        .join(format!(
            "ferrite-tsf-windows-keysink-{}",
            std::process::id()
        ));
    let runtime = ferrite_tsf_host::HostRuntime::default_at(&dir);
    let mut sink = WindowsKeySink::with_runtime(FakeContext::default(), &runtime);
    sink.activate().expect("sink activates");
    sink.focus().expect("sink focuses");
    for virtual_key in [0x4e, 0x49, 0x48, 0x41, 0x4f] {
        sink.on_key_down(virtual_key).expect("letter is supported");
    }
    assert_eq!(sink.host().context().page, 1);
    assert_eq!(sink.host().context().page_count, 1);
    let result = sink
        .on_key_down(virtual_key::DIGIT_1)
        .expect("candidate key is supported");
    assert_eq!(
        result.effect,
        ferrite_tsf::AdapterEffect::Commit("你好".to_owned())
    );
    assert_eq!(sink.host().config().candidate_count, 5);
    let learning_file = dir.join("learning.tsv");
    assert!(learning_file.exists(), "选择后应落盘学习数据");
    std::fs::remove_file(&learning_file).expect("learning removed");
    std::fs::remove_dir(&dir).expect("test dir removed");
}

#[test]
fn key_up_is_not_consumed_but_validates_the_virtual_key() {
    let mut sink = focused_sink();
    assert_eq!(sink.on_key_up(virtual_key::SHIFT), Ok(false));
    assert_eq!(sink.on_key_up(virtual_key::PAGE_UP), Ok(false));
    assert_eq!(sink.on_key_up(virtual_key::PAGE_DOWN), Ok(false));
    assert_eq!(
        sink.on_key_up(0x70),
        Err(WindowsSinkError::UnsupportedVirtualKey)
    );
}

#[test]
fn page_keys_switch_candidate_pages_through_the_windows_sink() {
    let mut sink = WindowsKeySink::new(FakeContext::default(), 1);
    sink.activate().expect("sink activates");
    sink.focus().expect("sink focuses");
    for virtual_key in [0x4e, 0x49, 0x48, 0x41, 0x4f] {
        sink.on_key_down(virtual_key).expect("letter is supported");
    }
    assert_eq!(sink.host().context().page, 1);
    assert_eq!(sink.host().context().page_count, 2);
    let paged = sink
        .on_key_down(virtual_key::PAGE_DOWN)
        .expect("page down is supported");
    assert_ne!(
        paged.effect,
        ferrite_tsf::AdapterEffect::Commit("你好".to_owned())
    );
    assert_eq!(sink.host().context().page, 2);
    let result = sink
        .on_key_down(virtual_key::DIGIT_1)
        .expect("candidate digit is supported");
    match result.effect {
        ferrite_tsf::AdapterEffect::Commit(text) => assert_ne!(text, "你好"),
        other => panic!("expected a commit, got {other:?}"),
    }
}
