#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! COM class factory and standard DLL exports for the Ferrite text service.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::core::{ComObject, Error, IUnknown, Interface, GUID, HRESULT};
use windows::Win32::Foundation::{BOOL, CLASS_E_CLASSNOTAVAILABLE, E_POINTER, S_FALSE, S_OK};

use crate::text_input_processor::{TsfTextServiceCom, DEFAULT_CANDIDATE_LIMIT};
use crate::tsf_bindings::{IClassFactory, IClassFactory_Impl, TEXT_SERVICE_CLSID};

const CLASS_E_NOAGGREGATION: HRESULT = HRESULT(0x80040110u32 as i32);

static LOCK_COUNT: AtomicUsize = AtomicUsize::new(0);
static OBJECT_COUNT: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn object_created() {
    OBJECT_COUNT.fetch_add(1, Ordering::SeqCst);
}

pub(crate) fn object_destroyed() {
    decrement(&OBJECT_COUNT);
}

fn decrement(counter: &AtomicUsize) {
    let mut current = counter.load(Ordering::SeqCst);
    while current > 0 {
        match counter.compare_exchange(current, current - 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
}

#[windows::core::implement(IClassFactory)]
pub struct TsfClassFactory;

impl TsfClassFactory {
    fn create() -> Self {
        object_created();
        Self
    }
}

impl Drop for TsfClassFactory {
    fn drop(&mut self) {
        object_destroyed();
    }
}

impl IClassFactory_Impl for TsfClassFactory_Impl {
    unsafe fn CreateInstance(
        &self,
        punkouter: *mut c_void,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        if !punkouter.is_null() {
            return Err(Error::from_hresult(CLASS_E_NOAGGREGATION));
        }
        if riid.is_null() || ppv.is_null() {
            return Err(Error::from_hresult(E_POINTER));
        }
        *ppv = std::ptr::null_mut();
        let object = ComObject::new(TsfTextServiceCom::new(DEFAULT_CANDIDATE_LIMIT));
        let unknown = object.to_interface::<IUnknown>();
        (unknown.vtable().QueryInterface)(unknown.as_raw(), riid, ppv).ok()
    }

    unsafe fn LockServer(&self, flock: BOOL) -> windows::core::Result<()> {
        if flock.as_bool() {
            LOCK_COUNT.fetch_add(1, Ordering::SeqCst);
        } else {
            decrement(&LOCK_COUNT);
        }
        Ok(())
    }
}

/// Standard COM export used by `CoCreateInstance` / TSF to load the class
/// factory for [`TEXT_SERVICE_CLSID`].
///
/// # Safety
/// `rclsid` and `riid` must be either null or point to valid `GUID` values, and
/// `ppv` must be either null or point to a writable pointer slot.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_POINTER;
    }
    unsafe { *ppv = std::ptr::null_mut() };
    let requested = unsafe { *rclsid };
    if requested != TEXT_SERVICE_CLSID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory = ComObject::new(TsfClassFactory::create());
    let unknown = factory.to_interface::<IUnknown>();
    unsafe { (unknown.vtable().QueryInterface)(unknown.as_raw(), riid, ppv) }
}

/// Standard COM export telling COM whether the DLL can be unloaded.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LOCK_COUNT.load(Ordering::SeqCst) == 0 && OBJECT_COUNT.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[cfg(test)]
mod tests;
