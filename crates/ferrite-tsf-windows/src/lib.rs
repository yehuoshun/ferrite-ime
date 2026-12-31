use ferrite_tsf::KeyEvent;
use ferrite_tsf_host::{DispatchResult, HostError, HostRuntime, TextServiceContext, TsfHost};

#[cfg(all(windows, feature = "com"))]
mod debug_log;

#[cfg(all(windows, feature = "com"))]
mod candidate_window;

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
    pub const ENTER: u16 = 0x0d;
    pub const ESCAPE: u16 = 0x1b;
    pub const SHIFT: u16 = 0x10;
    pub const SPACE: u16 = 0x20;
    pub const PAGE_UP: u16 = 0x21;
    pub const PAGE_DOWN: u16 = 0x22;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const DIGIT_0: u16 = 0x30;
    pub const DIGIT_1: u16 = 0x31;
    pub const DIGIT_9: u16 = 0x39;
    pub const LETTER_A: u16 = 0x41;
    pub const LETTER_Z: u16 = 0x5a;
    pub const OEM_1: u16 = 0xba;
    pub const OEM_COMMA: u16 = 0xbc;
    pub const OEM_PERIOD: u16 = 0xbe;
    pub const OEM_2: u16 = 0xbf;
    pub const OEM_4: u16 = 0xdb;
    pub const OEM_6: u16 = 0xdd;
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
        if self.host.lifecycle() != ferrite_tsf_host::HostLifecycle::Focused {
            return false;
        }
        match map_virtual_key(virtual_key) {
            Some(KeyEvent::Space | KeyEvent::Enter) => self.host.is_composing(),
            Some(KeyEvent::Up | KeyEvent::Down | KeyEvent::Left | KeyEvent::Right) => {
                self.host.is_composing()
            }
            Some(KeyEvent::Punctuation { .. }) => {
                self.host.mode() == ferrite_tsf::InputMode::Chinese
            }
            Some(_) => true,
            None => false,
        }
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
        virtual_key::PAGE_UP => Some(KeyEvent::PageUp),
        virtual_key::PAGE_DOWN => Some(KeyEvent::PageDown),
        virtual_key::SHIFT => Some(KeyEvent::Shift),
        virtual_key::SPACE => Some(KeyEvent::Space),
        virtual_key::ENTER => Some(KeyEvent::Enter),
        virtual_key::UP => Some(KeyEvent::Up),
        virtual_key::DOWN => Some(KeyEvent::Down),
        virtual_key::LEFT => Some(KeyEvent::Left),
        virtual_key::RIGHT => Some(KeyEvent::Right),
        virtual_key::OEM_COMMA => Some(KeyEvent::Punctuation {
            ascii: ',',
            chinese: '，',
        }),
        virtual_key::OEM_PERIOD => Some(KeyEvent::Punctuation {
            ascii: '.',
            chinese: '。',
        }),
        virtual_key::OEM_1 => Some(KeyEvent::Punctuation {
            ascii: ';',
            chinese: '；',
        }),
        virtual_key::OEM_2 => Some(KeyEvent::Punctuation {
            ascii: '/',
            chinese: '、',
        }),
        virtual_key::OEM_4 => Some(KeyEvent::Punctuation {
            ascii: '[',
            chinese: '【',
        }),
        virtual_key::OEM_6 => Some(KeyEvent::Punctuation {
            ascii: ']',
            chinese: '】',
        }),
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
mod tests;
