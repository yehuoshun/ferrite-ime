//! Local `ITfEditSession` COM interface declaration and its edit-session dispatch.

use windows::core::{IUnknown, IUnknown_Vtbl};

use super::TextEditSession_Impl;

/// Local declaration of the TSF `ITfEditSession` vtable.
///
/// `windows` imports Win32 interfaces without `_Impl` traits, so this local
/// interface mirrors the original vtable (same IID and method layout) to let
/// `#[implement]` build the COM object; `request_edit` casts it to the
/// imported `ITfEditSession` wrapper before calling `RequestEditSession`.
#[windows::core::interface("aa80e803-2021-11d2-93e0-0060b067b86e")]
pub unsafe trait ITfEditSession: IUnknown {
    unsafe fn DoEditSession(&self, ec: u32) -> windows::core::Result<()>;
}

// See `ComTsfBridge`: `#[implement]` dispatches to the generated outer wrapper.
impl ITfEditSession_Impl for TextEditSession_Impl {
    unsafe fn DoEditSession(&self, ec: u32) -> windows::core::Result<()> {
        let result = self.apply(ec);
        if let Err(error) = &result {
            crate::debug_log::log(&format!("DoEditSession failed ec={ec} error={error:?}"));
            if let Ok(mut state) = self.inner.try_borrow_mut() {
                state.record(error.code().0);
            }
        }
        result
    }
}
