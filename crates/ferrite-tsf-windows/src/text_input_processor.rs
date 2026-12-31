#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! `ITfTextInputProcessor` and `ITfThreadMgrEventSink` implementation.

use std::cell::RefCell;
use std::ffi::c_void;

use windows::core::{Error, IUnknown, Interface};
use windows::Win32::Foundation::{BOOL, E_FAIL, E_POINTER};
use windows::Win32::UI::TextServices::{
    ITfContext, ITfDocumentMgr, ITfKeyEventSink, ITfKeystrokeMgr, ITfSource, ITfThreadMgr,
};

use crate::class_factory::{object_created, object_destroyed};
use crate::text_service::WindowsTsfTextService;
use crate::tsf_bindings::{
    ITfTextInputProcessor, ITfTextInputProcessor_Impl, ITfThreadMgrEventSink,
    ITfThreadMgrEventSink_Impl,
};
use ferrite_tsf_host::HostRuntime;

struct TsfRuntime {
    service: WindowsTsfTextService,
    thread_mgr: Option<ITfThreadMgr>,
    key_sink: Option<ITfKeyEventSink>,
    tid: u32,
    sink_cookie: Option<u32>,
}

#[windows::core::implement(ITfTextInputProcessor, ITfThreadMgrEventSink)]
pub(crate) struct TsfTextServiceCom {
    runtime: RefCell<TsfRuntime>,
}

impl TsfTextServiceCom {
    #[cfg(test)]
    pub(crate) fn new(candidate_limit: usize) -> Self {
        Self::from_service(WindowsTsfTextService::new(candidate_limit))
    }

    /// 从 `data_dir()` 加载配置与学习数据后创建文本服务对象。
    pub(crate) fn from_default_runtime() -> Self {
        let runtime = HostRuntime::from_default_data_dir();
        Self::from_runtime(&runtime)
    }

    pub(crate) fn from_runtime(runtime: &HostRuntime) -> Self {
        Self::from_service(WindowsTsfTextService::with_runtime(runtime))
    }

    fn from_service(service: WindowsTsfTextService) -> Self {
        object_created();
        Self {
            runtime: RefCell::new(TsfRuntime {
                service,
                thread_mgr: None,
                key_sink: None,
                tid: 0,
                sink_cookie: None,
            }),
        }
    }

    fn current_top_context(thread_mgr: &ITfThreadMgr) -> Option<ITfContext> {
        unsafe { thread_mgr.GetFocus().ok()?.GetTop().ok() }
    }

    fn apply_focus(runtime: &RefCell<TsfRuntime>, context: Option<ITfContext>) {
        let mut runtime = runtime.borrow_mut();
        let _ = match context {
            Some(context) => runtime.service.focus_context(context),
            None => runtime.service.clear_focus(),
        };
    }

    fn rollback_activation(&self) {
        let mut runtime = self.runtime.borrow_mut();
        runtime.thread_mgr = None;
        runtime.key_sink = None;
        runtime.tid = 0;
        runtime.sink_cookie = None;
        let _ = runtime.service.deactivate();
    }
}

impl Drop for TsfTextServiceCom {
    fn drop(&mut self) {
        object_destroyed();
    }
}

impl ITfTextInputProcessor_Impl for TsfTextServiceCom_Impl {
    unsafe fn Activate(&self, ptim: *mut c_void, tid: u32) -> windows::core::Result<()> {
        crate::debug_log::log(&format!(
            "Activate start tid={tid} ptim_null={}",
            ptim.is_null()
        ));
        if ptim.is_null() {
            return Err(Error::from_hresult(E_POINTER));
        }
        let thread_mgr = ITfThreadMgr::from_raw_borrowed(&ptim)
            .cloned()
            .ok_or_else(|| Error::from_hresult(E_POINTER))?;
        let unknown: IUnknown = TsfTextServiceCom::cast::<IUnknown>(self)?;

        let key_sink = {
            let mut runtime = self.runtime.borrow_mut();
            if runtime.thread_mgr.is_some() {
                return Err(Error::from_hresult(E_FAIL));
            }
            if let Err(error) = runtime.service.activate(tid) {
                crate::debug_log::log(&format!("service.activate failed: {error:?}"));
                return Err(Error::from_hresult(E_FAIL));
            }
            let key_sink = match runtime.service.bridge().to_key_sink() {
                Ok(key_sink) => key_sink,
                Err(error) => {
                    crate::debug_log::log(&format!("to_key_sink failed: {error:?}"));
                    let _ = runtime.service.deactivate();
                    return Err(Error::from_hresult(E_FAIL));
                }
            };
            runtime.thread_mgr = Some(thread_mgr.clone());
            runtime.tid = tid;
            runtime.key_sink = Some(key_sink.clone());
            key_sink
        };

        let keystroke: ITfKeystrokeMgr = match thread_mgr.cast() {
            Ok(keystroke) => keystroke,
            Err(error) => {
                crate::debug_log::log(&format!("cast keystroke failed: {error:?}"));
                self.rollback_activation();
                return Err(Error::from_hresult(E_FAIL));
            }
        };
        let source: ITfSource = thread_mgr.cast().map_err(|error| {
            crate::debug_log::log(&format!("cast source failed: {error:?}"));
            self.rollback_activation();
            Error::from_hresult(E_FAIL)
        })?;
        let sink_cookie = source
            .AdviseSink(&ITfThreadMgrEventSink::IID, &unknown)
            .inspect_err(|error| {
                crate::debug_log::log(&format!("AdviseSink failed: {error:?}"));
                self.rollback_activation();
            })?;
        if let Err(error) = keystroke.AdviseKeyEventSink(tid, &key_sink, BOOL(1)) {
            crate::debug_log::log(&format!("AdviseKeyEventSink failed: {error:?}"));
            let _ = source.UnadviseSink(sink_cookie);
            self.rollback_activation();
            return Err(error);
        }
        self.runtime.borrow_mut().sink_cookie = Some(sink_cookie);

        let context = TsfTextServiceCom::current_top_context(&thread_mgr);
        crate::debug_log::log(&format!(
            "Activate advised tid={tid} cookie={sink_cookie} context={}",
            context.is_some()
        ));
        TsfTextServiceCom::apply_focus(&self.runtime, context);
        Ok(())
    }

    unsafe fn Deactivate(&self) -> windows::core::Result<()> {
        let (thread_mgr, tid, sink_cookie, _key_sink) = {
            let mut runtime = self.runtime.borrow_mut();
            (
                runtime.thread_mgr.take(),
                runtime.tid,
                runtime.sink_cookie.take(),
                runtime.key_sink.take(),
            )
        };
        if let Some(thread_mgr) = thread_mgr {
            if let Ok(keystroke) = thread_mgr.cast::<ITfKeystrokeMgr>() {
                let _ = keystroke.UnadviseKeyEventSink(tid);
            }
            if let (Some(cookie), Ok(source)) = (sink_cookie, thread_mgr.cast::<ITfSource>()) {
                let _ = source.UnadviseSink(cookie);
            }
        }
        let mut runtime = self.runtime.borrow_mut();
        runtime.tid = 0;
        runtime
            .service
            .deactivate()
            .map_err(|_| Error::from_hresult(E_FAIL))
    }
}

impl ITfThreadMgrEventSink_Impl for TsfTextServiceCom_Impl {
    unsafe fn OnInitDocumentMgr(&self, _pdim: *mut c_void) -> windows::core::Result<()> {
        Ok(())
    }

    unsafe fn OnUninitDocumentMgr(&self, _pdim: *mut c_void) -> windows::core::Result<()> {
        Ok(())
    }

    unsafe fn OnSetFocus(
        &self,
        pdimfocus: *mut c_void,
        _pdimprevfocus: *mut c_void,
    ) -> windows::core::Result<()> {
        let context = if pdimfocus.is_null() {
            None
        } else {
            ITfDocumentMgr::from_raw_borrowed(&pdimfocus)
                .cloned()
                .and_then(|document| document.GetTop().ok())
        };
        crate::debug_log::log(&format!(
            "OnSetFocus pdim_null={} context={}",
            pdimfocus.is_null(),
            context.is_some()
        ));
        TsfTextServiceCom::apply_focus(&self.runtime, context);
        Ok(())
    }

    unsafe fn OnPushContext(&self, pic: *mut c_void) -> windows::core::Result<()> {
        let context = if pic.is_null() {
            None
        } else {
            ITfContext::from_raw_borrowed(&pic).cloned()
        };
        crate::debug_log::log(&format!(
            "OnPushContext pic_null={} context={}",
            pic.is_null(),
            context.is_some()
        ));
        TsfTextServiceCom::apply_focus(&self.runtime, context);
        Ok(())
    }

    unsafe fn OnPopContext(&self, _pic: *mut c_void) -> windows::core::Result<()> {
        let thread_mgr = self.runtime.borrow().thread_mgr.clone();
        let context = thread_mgr
            .as_ref()
            .and_then(TsfTextServiceCom::current_top_context);
        crate::debug_log::log(&format!("OnPopContext context={}", context.is_some()));
        TsfTextServiceCom::apply_focus(&self.runtime, context);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
