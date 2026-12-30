#![cfg(all(windows, feature = "com"))]

use std::cell::{Ref, RefCell, RefMut};

use windows::Win32::Foundation::{BOOL, E_FAIL, E_INVALIDARG, LPARAM, WPARAM};
use windows::Win32::UI::TextServices::{ITfContext, ITfKeyEventSink, ITfKeyEventSink_Impl};

use crate::{WindowsKeySink, WindowsSinkError};
use ferrite_tsf_host::TextServiceContext;

/// A COM `ITfKeyEventSink` backed by the safe Windows key-sink façade.
///
/// The COM methods use `&self`, while the key sink has mutable host state. TSF
/// invokes these callbacks synchronously, so `RefCell` provides the required
/// interior mutability without adding an unsupported cross-thread contract.
#[windows::core::implement(ITfKeyEventSink)]
pub struct ComTsfBridge<C: TextServiceContext> {
    key_sink: RefCell<WindowsKeySink<C>>,
    context: Option<ITfContext>,
}

impl<C: TextServiceContext> ComTsfBridge<C> {
    pub fn new(key_sink: WindowsKeySink<C>) -> Self {
        Self {
            key_sink: RefCell::new(key_sink),
            context: None,
        }
    }

    /// Keep the focused context alive for the next edit-session implementation.
    pub fn attach_context(&mut self, context: ITfContext) {
        self.context = Some(context);
    }

    pub fn detach_context(&mut self) {
        self.context = None;
    }

    pub fn has_context(&self) -> bool {
        self.context.is_some()
    }

    pub fn key_sink(&self) -> Ref<'_, WindowsKeySink<C>> {
        self.key_sink.borrow()
    }

    pub fn key_sink_mut(&self) -> RefMut<'_, WindowsKeySink<C>> {
        self.key_sink.borrow_mut()
    }
}

impl<C: TextServiceContext> ITfKeyEventSink_Impl for ComTsfBridge<C> {
    fn OnSetFocus(&self, _fforeground: BOOL) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        Ok(self
            .key_sink
            .borrow()
            .on_test_key_down(wparam.0 as u16)
            .into())
    }

    fn OnTestKeyUp(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        let consumed = self
            .key_sink
            .borrow_mut()
            .on_key_up(wparam.0 as u16)
            .map_err(callback_error)?;
        Ok(consumed.into())
    }

    fn OnKeyDown(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        let consumed = match self.key_sink.borrow_mut().on_key_down(wparam.0 as u16) {
            Ok(result) => result.consumed,
            Err(WindowsSinkError::UnsupportedVirtualKey) => false,
            Err(error) => return Err(callback_error(error)),
        };
        Ok(consumed.into())
    }

    fn OnKeyUp(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        let consumed = self
            .key_sink
            .borrow_mut()
            .on_key_up(wparam.0 as u16)
            .map_err(callback_error)?;
        Ok(consumed.into())
    }

    fn OnPreservedKey(
        &self,
        _pic: Option<&ITfContext>,
        _rguid: *const windows::core::GUID,
    ) -> windows::core::Result<BOOL> {
        Ok(false.into())
    }
}

fn callback_error(error: WindowsSinkError) -> windows::core::Error {
    match error {
        WindowsSinkError::UnsupportedVirtualKey => windows::core::Error::from_hresult(E_INVALIDARG),
        WindowsSinkError::Host(_) => windows::core::Error::from_hresult(E_FAIL),
    }
}
