use windows::core::{ComObject, Interface};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_ThreadMgr, ITfTextInputProcessor as ImportedProcessor, ITfThreadMgr,
};

use super::TsfTextServiceCom;
use crate::text_service::WindowsTsfServiceState;
use crate::tsf_bindings::ITfTextInputProcessor as LocalProcessor;

#[test]
fn runtime_loaded_from_data_dir_reaches_the_text_service() {
    use std::fs;
    use std::path::Path;

    use ferrite_config::{config_path, Config};
    use ferrite_tsf_host::HostRuntime;

    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("tmp")
        .join(format!(
            "ferrite-tsf-windows-runtime-{}",
            std::process::id()
        ));
    fs::create_dir_all(&dir).expect("test dir created");
    Config {
        candidate_count: 1,
        ..Config::default()
    }
    .save(&dir)
    .expect("config saves");
    let runtime = HostRuntime::load(&dir).expect("runtime loads");
    let object = ComObject::new(TsfTextServiceCom::from_runtime(&runtime));
    let limit = object
        .get()
        .runtime
        .borrow()
        .service
        .bridge()
        .key_sink()
        .host()
        .config()
        .candidate_count;
    assert_eq!(limit, 1);
    fs::remove_file(config_path(&dir)).expect("config removed");
    fs::remove_dir(&dir).expect("test dir removed");
}

#[test]
fn activate_rejects_a_null_thread_manager_and_deactivate_accepts_a_fresh_object() {
    let object = ComObject::new(TsfTextServiceCom::new(5));
    let local: LocalProcessor = object.to_interface();
    let processor: ImportedProcessor = local.cast().expect("cast to TSF processor");

    let result = unsafe { processor.Activate(None::<&ITfThreadMgr>, 42) };
    assert!(result.is_err());
    assert_eq!(
        object.get().runtime.borrow().service.state(),
        WindowsTsfServiceState::Created
    );

    unsafe { processor.Deactivate() }.expect("fresh service deactivates");
    assert_eq!(
        object.get().runtime.borrow().service.state(),
        WindowsTsfServiceState::Deactivated
    );
}

#[test]
fn activate_requires_a_text_service_client_id_and_rolls_back() {
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let uninitialize = init.0 >= 0;
    let thread_mgr: ITfThreadMgr =
        unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }
            .expect("create TSF thread manager");
    let tid = unsafe { thread_mgr.Activate() }.expect("activate TSF thread manager");

    {
        let object = ComObject::new(TsfTextServiceCom::new(5));
        let local: LocalProcessor = object.to_interface();
        let processor: ImportedProcessor = local.cast().expect("cast to TSF processor");

        // TSF only advises key event sinks for ids it allocated for a text service.
        // The thread manager's own client id is rejected with E_INVALIDARG on Windows.
        let result = unsafe { processor.Activate(&thread_mgr, tid) };
        let runtime = object.get().runtime.borrow();
        if result.is_err() {
            assert_eq!(runtime.service.state(), WindowsTsfServiceState::Deactivated);
            assert!(runtime.thread_mgr.is_none());
            assert!(runtime.key_sink.is_none());
            assert!(runtime.sink_cookie.is_none());
            assert_eq!(runtime.tid, 0);
        } else {
            assert!(matches!(
                runtime.service.state(),
                WindowsTsfServiceState::Active | WindowsTsfServiceState::Focused
            ));
            assert_eq!(runtime.tid, tid);
        }
        drop(runtime);
        if result.is_ok() {
            unsafe { processor.Deactivate() }.expect("deactivate text service");
        } else {
            assert!(unsafe { processor.Deactivate() }.is_err());
        }
        let runtime = object.get().runtime.borrow();
        assert_eq!(runtime.service.state(), WindowsTsfServiceState::Deactivated);
        assert!(runtime.thread_mgr.is_none());
        assert!(runtime.key_sink.is_none());
        assert_eq!(runtime.tid, 0);
    }

    let _ = unsafe { thread_mgr.Deactivate() };
    if uninitialize {
        unsafe { CoUninitialize() };
    }
}

#[test]
fn activate_rejects_a_second_activation_on_the_same_object() {
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let uninitialize = init.0 >= 0;
    let thread_mgr: ITfThreadMgr =
        unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }
            .expect("create TSF thread manager");
    let tid = unsafe { thread_mgr.Activate() }.expect("activate TSF thread manager");

    {
        let object = ComObject::new(TsfTextServiceCom::new(5));
        let local: LocalProcessor = object.to_interface();
        let processor: ImportedProcessor = local.cast().expect("cast to TSF processor");
        {
            let mut runtime = object.get().runtime.borrow_mut();
            runtime.thread_mgr = Some(thread_mgr.clone());
            runtime.tid = tid;
        }
        let second = unsafe { processor.Activate(&thread_mgr, tid) };
        assert!(second.is_err());
        let runtime = object.get().runtime.borrow();
        assert_eq!(runtime.tid, tid);
        assert!(runtime.thread_mgr.is_some());
        assert_eq!(runtime.service.state(), WindowsTsfServiceState::Created);
    }

    let _ = unsafe { thread_mgr.Deactivate() };
    if uninitialize {
        unsafe { CoUninitialize() };
    }
}
