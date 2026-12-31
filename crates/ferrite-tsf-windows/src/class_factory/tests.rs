use std::ffi::c_void;

use windows::core::{IUnknown, Interface, GUID};
use windows::Win32::Foundation::{BOOL, CLASS_E_CLASSNOTAVAILABLE, E_POINTER, S_FALSE, S_OK};
use windows::Win32::System::Com::IClassFactory as ImportedClassFactory;
use windows::Win32::UI::TextServices::{
    ITfTextInputProcessor as ImportedProcessor, ITfThreadMgrEventSink as ImportedSink,
};

use super::{DllCanUnloadNow, DllGetClassObject};
use crate::tsf_bindings::TEXT_SERVICE_CLSID;

#[test]
fn dll_get_class_object_creates_a_processor_and_counts_live_objects() {
    let mut ppv: *mut c_void = std::ptr::null_mut();
    let hr =
        unsafe { DllGetClassObject(&TEXT_SERVICE_CLSID, &ImportedClassFactory::IID, &mut ppv) };
    assert_eq!(hr, S_OK);
    assert!(!ppv.is_null());
    let factory: ImportedClassFactory = unsafe { Interface::from_raw(ppv) };

    let processor: ImportedProcessor =
        unsafe { factory.CreateInstance(None::<&IUnknown>) }.expect("create text service");
    let sink: ImportedSink = processor
        .cast()
        .expect("text service exposes ITfThreadMgrEventSink");
    drop(sink);

    assert_eq!(DllCanUnloadNow(), S_FALSE);
    unsafe { factory.LockServer(BOOL(1)) }.expect("lock server");
    assert_eq!(DllCanUnloadNow(), S_FALSE);
    unsafe { factory.LockServer(BOOL(0)) }.expect("unlock server");
    drop(processor);
    drop(factory);
}

#[test]
fn dll_get_class_object_validates_arguments_and_clsid() {
    let mut ppv: *mut c_void = std::ptr::null_mut();
    let wrong = GUID::from_u128(0x1234);
    let hr = unsafe { DllGetClassObject(&wrong, &ImportedClassFactory::IID, &mut ppv) };
    assert_eq!(hr, CLASS_E_CLASSNOTAVAILABLE);
    assert!(ppv.is_null());

    let hr = unsafe { DllGetClassObject(std::ptr::null(), &ImportedClassFactory::IID, &mut ppv) };
    assert_eq!(hr, E_POINTER);

    let hr = unsafe { DllGetClassObject(&TEXT_SERVICE_CLSID, std::ptr::null(), &mut ppv) };
    assert_eq!(hr, E_POINTER);

    let hr = unsafe {
        DllGetClassObject(
            &TEXT_SERVICE_CLSID,
            &ImportedClassFactory::IID,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(hr, E_POINTER);
}
