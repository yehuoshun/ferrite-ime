use ferrite_tsf::KeyEvent;
use ferrite_tsf_host::{DispatchResult, HostError, HostRuntime, TextServiceContext, TsfHost};

#[cfg(all(windows, feature = "com"))]
mod com;

#[cfg(all(windows, feature = "com"))]
mod edit_session;

#[cfg(all(windows, feature = "com"))]
mod text_service;

#[cfg(all(windows, feature = "com"))]
mod class_factory;

#[cfg(all(windows, feature = "com"))]
mod text_input_processor;

#[cfg(all(windows, feature = "com"))]
mod tsf_bindings;

#[cfg(all(windows, feature = "com"))]
pub mod registration;

#[cfg(all(windows, feature = "com"))]
pub use class_factory::{DllCanUnloadNow, DllGetClassObject};

#[cfg(all(windows, feature = "com"))]
pub use com::ComTsfBridge;

#[cfg(all(windows, feature = "com"))]
pub use edit_session::TsfEditSessionContext;

#[cfg(all(windows, feature = "com"))]
pub use text_service::{WindowsTsfServiceState, WindowsTsfTextService};

#[cfg(all(windows, feature = "com"))]
pub use tsf_bindings::{
    TEXT_SERVICE_CLSID, TEXT_SERVICE_DESCRIPTION, TEXT_SERVICE_DLL_NAME, TEXT_SERVICE_LANGID,
    TEXT_SERVICE_PROFILE_GUID,
};

/// Windows virtual-key codes consumed by the first TSF key sink.
pub mod virtual_key {
    pub const BACKSPACE: u16 = 0x08;
    pub const ESCAPE: u16 = 0x1b;
    pub const SHIFT: u16 = 0x10;
    pub const DIGIT_0: u16 = 0x30;
    pub const DIGIT_1: u16 = 0x31;
    pub const DIGIT_9: u16 = 0x39;
    pub const LETTER_A: u16 = 0x41;
    pub const LETTER_Z: u16 = 0x5a;
}

/// Errors returned by the Windows TSF key-sink façade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsSinkError {
    Host(HostError),
    UnsupportedVirtualKey,
}

impl From<HostError> for WindowsSinkError {
    fn from(error: HostError) -> Self {
        Self::Host(error)
    }
}

/// Key-sink façade matching the responsibilities of `ITfKeyEventSink`.
///
/// The actual COM object and TSF registration are intentionally outside this
/// crate's first safe boundary. A Windows COM implementation can call these
/// methods from `OnTestKeyDown`, `OnKeyDown`, and `OnKeyUp`.
#[derive(Debug)]
pub struct WindowsKeySink<C> {
    host: TsfHost<C>,
}

impl<C: TextServiceContext> WindowsKeySink<C> {
    pub fn new(context: C, candidate_limit: usize) -> Self {
        Self {
            host: TsfHost::new(context, candidate_limit),
        }
    }

    /// 使用从数据目录加载的配置与学习数据构造按键 sink。
    pub fn with_runtime(context: C, runtime: &HostRuntime) -> Self {
        Self {
            host: TsfHost::with_runtime(context, runtime),
        }
    }

    pub fn host(&self) -> &TsfHost<C> {
        &self.host
    }

    pub fn host_mut(&mut self) -> &mut TsfHost<C> {
        &mut self.host
    }

    /// Corresponds to the COM sink's `OnTestKeyDown` decision.
    pub fn on_test_key_down(&self, virtual_key: u16) -> bool {
        map_virtual_key(virtual_key).is_some()
            && self.host.lifecycle() == ferrite_tsf_host::HostLifecycle::Focused
    }

    /// Corresponds to the COM sink's `OnKeyDown` callback.
    pub fn on_key_down(&mut self, virtual_key: u16) -> Result<DispatchResult, WindowsSinkError> {
        let event = map_virtual_key(virtual_key).ok_or(WindowsSinkError::UnsupportedVirtualKey)?;
        self.host.handle_key(event).map_err(Into::into)
    }

    /// The first implementation does not need key-up state.
    pub fn on_key_up(&mut self, virtual_key: u16) -> Result<bool, WindowsSinkError> {
        if map_virtual_key(virtual_key).is_none() {
            return Err(WindowsSinkError::UnsupportedVirtualKey);
        }
        Ok(false)
    }

    pub fn activate(&mut self) -> Result<(), WindowsSinkError> {
        self.host.register().map_err(Into::into)
    }

    pub fn focus(&mut self) -> Result<(), WindowsSinkError> {
        self.host.focus().map_err(Into::into)
    }

    pub fn suspend(&mut self) -> Result<(), WindowsSinkError> {
        self.host.suspend().map_err(Into::into)
    }

    pub fn deactivate(&mut self) -> Result<(), WindowsSinkError> {
        self.host.shutdown().map_err(Into::into)
    }
}

fn map_virtual_key(virtual_key: u16) -> Option<KeyEvent> {
    match virtual_key {
        virtual_key::BACKSPACE => Some(KeyEvent::Backspace),
        virtual_key::ESCAPE => Some(KeyEvent::Escape),
        virtual_key::SHIFT => Some(KeyEvent::Shift),
        virtual_key::DIGIT_1..=virtual_key::DIGIT_9 => {
            Some(KeyEvent::Digit((virtual_key - virtual_key::DIGIT_0) as u8))
        }
        virtual_key::LETTER_A..=virtual_key::LETTER_Z => Some(KeyEvent::Character(
            (b'a' + (virtual_key - virtual_key::LETTER_A) as u8) as char,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{virtual_key, WindowsKeySink, WindowsSinkError};
    use ferrite_tsf::{CandidateItem, InputMode};
    use ferrite_tsf_host::TextServiceContext;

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
        assert_eq!(
            sink.on_key_up(0x70),
            Err(WindowsSinkError::UnsupportedVirtualKey)
        );
    }
}
