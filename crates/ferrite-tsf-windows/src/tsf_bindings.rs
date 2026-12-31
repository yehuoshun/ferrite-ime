#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! Local COM declarations for the TSF text-service entry points.
//!
//! `windows` 0.58 imports Win32 interfaces without `_Impl` traits, so the
//! interfaces whose vtables this crate implements are mirrored locally with
//! their original IIDs and method layouts.

use std::ffi::c_void;

use windows::core::{IUnknown, IUnknown_Vtbl, GUID};
use windows::Win32::Foundation::{BOOL, LPARAM, WPARAM};

/// CLSID under which the Ferrite text service is registered.
pub const TEXT_SERVICE_CLSID: GUID = GUID::from_u128(0x8f3c2b7a_4d56_4e2f_9a1b_6c7d8e9f0a1b);
/// Profile GUID of the Simplified Chinese profile.
pub const TEXT_SERVICE_PROFILE_GUID: GUID = GUID::from_u128(0xc1a2b3c4_d5e6_4f70_8a9b_0c1d2e3f4a5b);
/// Language id (zh-CN) of the registered profile.
pub const TEXT_SERVICE_LANGID: u16 = 0x0804;
/// Display description shown in the TSF language bar / settings.
pub const TEXT_SERVICE_DESCRIPTION: &str = "Ferrite 输入法";
/// File name of the text-service DLL next to the registration helper.
pub const TEXT_SERVICE_DLL_NAME: &str = "ferrite_tsf_windows.dll";

#[windows::core::interface("aa80e7f7-2021-11d2-93e0-0060b067b86e")]
pub unsafe trait ITfTextInputProcessor: IUnknown {
    unsafe fn Activate(&self, ptim: *mut c_void, tid: u32) -> windows::core::Result<()>;

    unsafe fn Deactivate(&self) -> windows::core::Result<()>;
}

#[windows::core::interface("aa80e80e-2021-11d2-93e0-0060b067b86e")]
pub unsafe trait ITfThreadMgrEventSink: IUnknown {
    unsafe fn OnInitDocumentMgr(&self, pdim: *mut c_void) -> windows::core::Result<()>;

    unsafe fn OnUninitDocumentMgr(&self, pdim: *mut c_void) -> windows::core::Result<()>;

    unsafe fn OnSetFocus(
        &self,
        pdimfocus: *mut c_void,
        pdimprevfocus: *mut c_void,
    ) -> windows::core::Result<()>;

    unsafe fn OnPushContext(&self, pic: *mut c_void) -> windows::core::Result<()>;

    unsafe fn OnPopContext(&self, pic: *mut c_void) -> windows::core::Result<()>;
}

#[windows::core::interface("00000001-0000-0000-c000-000000000046")]
pub unsafe trait IClassFactory: IUnknown {
    unsafe fn CreateInstance(
        &self,
        punkouter: *mut c_void,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> windows::core::Result<()>;

    unsafe fn LockServer(&self, flock: BOOL) -> windows::core::Result<()>;
}

/// Local declaration of the TSF `ITfKeyEventSink` vtable.
///
/// `windows` imports Win32 interfaces without `_Impl` traits, so this local
/// interface mirrors the original vtable (same IID and method layout) to let
/// `#[implement]` build the COM object.
#[windows::core::interface("aa80e7f5-2021-11d2-93e0-0060b067b86e")]
pub unsafe trait ITfKeyEventSink: IUnknown {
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
        rguid: *const GUID,
        eaten: *mut BOOL,
    ) -> windows::core::Result<()>;
}

/// Local declaration of the TSF `ITfCompositionSink` vtable.
///
/// Passed to `ITfContextComposition::StartComposition`; the TSF implementation
/// rejects a NULL sink with `E_INVALIDARG` even though the documentation marks
/// it optional.
#[windows::core::interface("a781718c-579a-4b15-a280-32b8577acc5e")]
pub unsafe trait ITfCompositionSink: IUnknown {
    unsafe fn OnCompositionTerminated(
        &self,
        ecwrite: u32,
        pcomposition: *mut c_void,
    ) -> windows::core::Result<()>;
}

/// Format a GUID as a registry key name, including braces.
pub fn guid_to_registry_string(guid: &GUID) -> String {
    let tail = guid.data4;
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        guid.data1,
        guid.data2,
        guid.data3,
        tail[0],
        tail[1],
        tail[2],
        tail[3],
        tail[4],
        tail[5],
        tail[6],
        tail[7]
    )
}
