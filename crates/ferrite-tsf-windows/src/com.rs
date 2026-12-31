#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

use std::cell::{Ref, RefCell, RefMut};
use std::ffi::c_void;
use std::rc::Rc;

use windows::core::{IUnknown, IUnknown_Vtbl, Interface};
use windows::Win32::Foundation::{BOOL, E_FAIL, E_INVALIDARG, LPARAM, WPARAM};
use windows::Win32::UI::TextServices::ITfContext;

use crate::edit_session::TsfEditSessionContext;
use crate::{WindowsKeySink, WindowsSinkError};
use ferrite_tsf_host::HostRuntime;

/// Local declaration of the TSF `ITfKeyEventSink` vtable.
///
/// `windows` imports Win32 interfaces without `_Impl` traits, so this local
/// interface mirrors the original vtable (same IID and method layout) to let
/// `#[implement]` build the COM object.
#[windows::core::interface("aa80e7f5-2021-11d2-93e0-0060b067b86e")]
unsafe trait ITfKeyEventSink: IUnknown {
    unsafe fn OnSetFocus(&self, fforeground: BOOL) -> windows::core::Result<()>;

    unsafe fn OnTestKeyDown(
        &self,
        pic: *mut c_void,
        wparam: WPARAM,
        lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()>;

    unsafe fn OnTestKeyUp(
        &self,
        pic: *mut c_void,
        wparam: WPARAM,
        lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()>;

    unsafe fn OnKeyDown(
        &self,
        pic: *mut c_void,
        wparam: WPARAM,
        lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()>;

    unsafe fn OnKeyUp(
        &self,
        pic: *mut c_void,
        wparam: WPARAM,
        lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()>;

    unsafe fn OnPreservedKey(
        &self,
        pic: *mut c_void,
        rguid: *const windows::core::GUID,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()>;
}

/// A COM `ITfKeyEventSink` backed by the safe Windows key-sink façade and the
/// TSF edit-session context.
///
/// The COM methods use `&self`, while the key sink has mutable host state. TSF
/// invokes these callbacks synchronously, so `RefCell` provides the required
/// interior mutability without adding an unsupported cross-thread contract.
#[windows::core::implement(ITfKeyEventSink)]
pub struct ComTsfBridge {
    key_sink: Rc<RefCell<WindowsKeySink<TsfEditSessionContext>>>,
}

impl ComTsfBridge {
    pub fn new(candidate_limit: usize) -> Self {
        Self {
            key_sink: Rc::new(RefCell::new(WindowsKeySink::new(
                TsfEditSessionContext::new(),
                candidate_limit,
            ))),
        }
    }

    /// 使用从数据目录加载的配置与学习数据构建 COM key sink。
    pub fn with_runtime(runtime: &HostRuntime) -> Self {
        Self {
            key_sink: Rc::new(RefCell::new(WindowsKeySink::with_runtime(
                TsfEditSessionContext::new(),
                runtime,
            ))),
        }
    }

    /// Build a COM ITfKeyEventSink over the same sink state so a TSF text
    /// service can advise it with ITfKeystrokeMgr::AdviseKeyEventSink.
    pub fn to_key_sink(
        &self,
    ) -> windows::core::Result<windows::Win32::UI::TextServices::ITfKeyEventSink> {
        let local: ITfKeyEventSink = ComTsfBridge {
            key_sink: Rc::clone(&self.key_sink),
        }
        .into();
        local.cast()
    }

    /// Attach the focused context that receives edit-session text changes.
    pub fn attach_context(&mut self, context: ITfContext) {
        self.key_sink
            .borrow_mut()
            .host_mut()
            .context_mut()
            .bind_context(context);
    }

    pub fn detach_context(&mut self) {
        self.key_sink
            .borrow_mut()
            .host_mut()
            .context_mut()
            .detach_context();
    }

    pub fn set_thread_id(&mut self, thread_id: u32) {
        self.key_sink
            .borrow_mut()
            .host_mut()
            .context_mut()
            .set_thread_id(thread_id);
    }

    pub fn has_context(&self) -> bool {
        self.key_sink.borrow().host().context().has_context()
    }

    pub fn key_sink(&self) -> Ref<'_, WindowsKeySink<TsfEditSessionContext>> {
        self.key_sink.borrow()
    }

    pub fn key_sink_mut(&self) -> RefMut<'_, WindowsKeySink<TsfEditSessionContext>> {
        self.key_sink.borrow_mut()
    }
}

// `#[implement]` wraps the user struct in a generated `ComTsfBridge_Impl` COM
// object and dispatches the vtable to that outer type, so the `_Impl` trait is
// implemented for the generated wrapper (fields are reached through `Deref`).
impl ITfKeyEventSink_Impl for ComTsfBridge_Impl {
    unsafe fn OnSetFocus(&self, _fforeground: BOOL) -> windows::core::Result<()> {
        Ok(())
    }

    unsafe fn OnTestKeyDown(
        &self,
        _pic: *mut c_void,
        wparam: WPARAM,
        _lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()> {
        let consumed = self.key_sink.borrow().on_test_key_down(wparam.0 as u16);
        if !eaten.is_null() {
            *eaten = BOOL(consumed as i32);
        }
        Ok(())
    }

    unsafe fn OnTestKeyUp(
        &self,
        _pic: *mut c_void,
        wparam: WPARAM,
        _lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()> {
        let consumed = match self.key_sink.borrow_mut().on_key_up(wparam.0 as u16) {
            Ok(consumed) => consumed,
            Err(WindowsSinkError::UnsupportedVirtualKey) => false,
            Err(error) => return Err(callback_error(error)),
        };
        if !eaten.is_null() {
            *eaten = BOOL(consumed as i32);
        }
        Ok(())
    }

    unsafe fn OnKeyDown(
        &self,
        pic: *mut c_void,
        wparam: WPARAM,
        _lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()> {
        let mut sink = self.key_sink.borrow_mut();
        if let Some(context) = ITfContext::from_raw_borrowed(&pic).cloned() {
            sink.host_mut().context_mut().bind_context(context);
        }
        let consumed = match sink.on_key_down(wparam.0 as u16) {
            Ok(result) => result.consumed,
            Err(WindowsSinkError::UnsupportedVirtualKey) => false,
            Err(error) => return Err(callback_error(error)),
        };
        if !eaten.is_null() {
            *eaten = BOOL(consumed as i32);
        }
        Ok(())
    }

    unsafe fn OnKeyUp(
        &self,
        _pic: *mut c_void,
        wparam: WPARAM,
        _lparam: LPARAM,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()> {
        let consumed = match self.key_sink.borrow_mut().on_key_up(wparam.0 as u16) {
            Ok(consumed) => consumed,
            Err(WindowsSinkError::UnsupportedVirtualKey) => false,
            Err(error) => return Err(callback_error(error)),
        };
        if !eaten.is_null() {
            *eaten = BOOL(consumed as i32);
        }
        Ok(())
    }

    unsafe fn OnPreservedKey(
        &self,
        _pic: *mut c_void,
        _rguid: *const windows::core::GUID,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()> {
        if !eaten.is_null() {
            *eaten = BOOL(0);
        }
        Ok(())
    }
}

fn callback_error(error: WindowsSinkError) -> windows::core::Error {
    match error {
        WindowsSinkError::UnsupportedVirtualKey => windows::core::Error::from_hresult(E_INVALIDARG),
        WindowsSinkError::Host(_) => windows::core::Error::from_hresult(E_FAIL),
    }
}

#[cfg(test)]
mod tests {
    use super::ComTsfBridge;
    use windows::core::Interface;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::TextServices::ITfKeyEventSink as ImportedSink;

    #[test]
    fn com_object_dispatches_calls_through_the_tsf_vtable_layout() {
        let bridge = ComTsfBridge::new(5);
        {
            let mut sink = bridge.key_sink_mut();
            sink.activate().expect("sink activates");
            sink.focus().expect("sink focuses");
        }
        let local: super::ITfKeyEventSink = bridge.into();
        let sink: ImportedSink = local.cast().expect("IID matches TSF key sink");
        let eaten = unsafe { sink.OnTestKeyDown(None, WPARAM(0x41), LPARAM(0)) }
            .expect("supported key is tested");
        assert!(eaten.as_bool());
        let eaten = unsafe { sink.OnTestKeyDown(None, WPARAM(0x70), LPARAM(0)) }
            .expect("unknown key is tested");
        assert!(!eaten.as_bool());
        let eaten = unsafe { sink.OnKeyDown(None, WPARAM(0x41), LPARAM(0)) }
            .expect("supported key is dispatched");
        assert!(eaten.as_bool());
        let eaten = unsafe { sink.OnKeyUp(None, WPARAM(0x41), LPARAM(0)) }
            .expect("supported key-up is accepted");
        assert!(!eaten.as_bool());
        let eaten = unsafe { sink.OnTestKeyUp(None, WPARAM(0x70), LPARAM(0)) }
            .expect("unknown key-up is tested without failing");
        assert!(!eaten.as_bool());
        let eaten = unsafe { sink.OnKeyUp(None, WPARAM(0x70), LPARAM(0)) }
            .expect("unknown key-up is accepted without failing");
        assert!(!eaten.as_bool());
    }
}
