#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! `ITfContext`-backed [`TextServiceContext`] applying edits through TSF edit sessions.
//! COM calls stay in this module; the rest of the crate remains safe Rust.

use std::cell::RefCell;
use std::rc::Rc;

use windows::core::Interface;
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfContext, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_ES_READWRITE, TF_ES_SYNC,
    TF_E_DISCONNECTED,
};

use ferrite_config::Theme;
use ferrite_tsf::{CandidateItem, InputMode};
use ferrite_tsf_host::TextServiceContext;

use crate::candidate_window::{ClickHandler, WindowPresenter};

mod session;
#[cfg(test)]
mod tests;

#[cfg(test)]
use session::{plan_action, EditAction};
use session::{to_utf16, EditOperation, ITfEditSession, TextEditSession};

struct Inner {
    thread_id: u32,
    context: Option<ITfContext>,
    composition: Option<ITfComposition>,
    candidates: Vec<CandidateItem>,
    mode: Option<InputMode>,
    last_error: Option<i32>,
    page: usize,
    page_count: usize,
    highlighted: usize,
    window: WindowPresenter,
}

impl Inner {
    fn record(&mut self, code: i32) {
        if code < 0 {
            self.last_error = Some(code);
        }
    }
}

/// TSF text context that mutates the focused `ITfContext` via edit sessions.
#[derive(Clone)]
pub struct TsfEditSessionContext {
    inner: Rc<RefCell<Inner>>,
    click_handler: ClickHandler,
}

impl Default for TsfEditSessionContext {
    fn default() -> Self {
        let click_handler: ClickHandler = Rc::new(RefCell::new(None));
        let window = WindowPresenter::new(Theme::default(), Rc::clone(&click_handler));
        let inner = Inner {
            thread_id: 0,
            context: None,
            composition: None,
            candidates: Vec::new(),
            mode: None,
            last_error: None,
            page: 0,
            page_count: 0,
            highlighted: 0,
            window,
        };
        Self {
            inner: Rc::new(RefCell::new(inner)),
            click_handler,
        }
    }
}

impl TsfEditSessionContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_theme(theme: Theme) -> Self {
        let context = Self::default();
        context.inner.borrow_mut().window =
            WindowPresenter::new(theme, Rc::clone(&context.click_handler));
        context
    }

    /// Shared slot through which the candidate window reports a clicked digit.
    pub fn click_handler(&self) -> ClickHandler {
        Rc::clone(&self.click_handler)
    }

    pub fn set_thread_id(&mut self, thread_id: u32) {
        self.inner.borrow_mut().thread_id = thread_id;
    }

    /// Attach the context that receives edits; a different context ends any
    /// in-progress composition in the previous document first.
    pub fn bind_context(&mut self, context: ITfContext) {
        let same = {
            let state = self.inner.borrow();
            state
                .context
                .as_ref()
                .is_some_and(|current| current.as_raw() == context.as_raw())
        };
        if same {
            return;
        }
        if self.has_context() {
            self.clear_composition();
        }
        let mut state = self.inner.borrow_mut();
        state.context = Some(context);
        state.composition = None;
        state.candidates.clear();
        state.page = 0;
        state.page_count = 0;
        state.window.hide();
    }

    pub fn detach_context(&mut self) {
        let mut state = self.inner.borrow_mut();
        state.context = None;
        state.composition = None;
        state.candidates.clear();
        state.page = 0;
        state.page_count = 0;
        state.window.hide();
    }

    pub fn has_context(&self) -> bool {
        self.inner.borrow().context.is_some()
    }

    pub fn is_composing(&self) -> bool {
        self.inner.borrow().composition.is_some()
    }

    pub fn candidates(&self) -> Vec<CandidateItem> {
        self.inner.borrow().candidates.clone()
    }

    pub fn candidate_page(&self) -> (usize, usize) {
        let state = self.inner.borrow();
        (state.page, state.page_count)
    }

    pub fn mode(&self) -> Option<InputMode> {
        self.inner.borrow().mode
    }

    /// Most recent failed HRESULT recorded by a synchronous or asynchronous edit.
    pub fn last_error(&self) -> Option<i32> {
        self.inner.borrow().last_error
    }

    fn request_edit(&mut self, operation: EditOperation) {
        let (context, thread_id) = {
            let state = self.inner.borrow();
            (state.context.clone(), state.thread_id)
        };
        let Some(context) = context else {
            self.inner.borrow_mut().record(TF_E_DISCONNECTED.0);
            return;
        };
        let local: ITfEditSession = TextEditSession::new(Rc::clone(&self.inner), operation).into();
        let session: windows::Win32::UI::TextServices::ITfEditSession = match local.cast() {
            Ok(session) => session,
            Err(error) => {
                self.inner.borrow_mut().record(error.code().0);
                return;
            }
        };
        let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
        // SAFETY: `context` belongs to this service and the session edits only inside `DoEditSession`.
        let result = unsafe { context.RequestEditSession(thread_id, &session, flags) };
        match result {
            Ok(hresult) => {
                crate::debug_log::log(&format!(
                    "RequestEditSession ok tid={thread_id} flags=0x{:X} hr=0x{:08X}",
                    flags.0, hresult.0 as u32
                ));
                self.inner.borrow_mut().record(hresult.0);
            }
            Err(error) => {
                crate::debug_log::log(&format!(
                    "RequestEditSession err tid={thread_id} flags=0x{:X} error={error:?}",
                    flags.0
                ));
                self.inner.borrow_mut().record(error.code().0);
            }
        }
    }
}

impl TextServiceContext for TsfEditSessionContext {
    fn update_composition(
        &mut self,
        text: &str,
        candidates: &[CandidateItem],
        page: usize,
        page_count: usize,
        highlighted: usize,
    ) {
        crate::debug_log::log(&format!(
            "update_composition text={text:?} candidates={} page={page}/{page_count} highlighted={highlighted}",
            candidates.len()
        ));
        {
            let mut state = self.inner.borrow_mut();
            state.candidates.clear();
            state.candidates.extend_from_slice(candidates);
            state.page = page;
            state.page_count = page_count;
            state.highlighted = highlighted;
        }
        self.request_edit(EditOperation::UpdateComposition {
            text: to_utf16(text),
        });
    }

    fn clear_composition(&mut self) {
        let has_composition = {
            let mut state = self.inner.borrow_mut();
            state.candidates.clear();
            state.page = 0;
            state.page_count = 0;
            state.highlighted = 0;
            state.window.hide();
            state.composition.is_some()
        };
        if has_composition {
            self.request_edit(EditOperation::ClearComposition);
        }
    }

    fn commit_text(&mut self, text: &str) {
        self.request_edit(EditOperation::Commit {
            text: to_utf16(text),
        });
    }

    fn mode_changed(&mut self, mode: InputMode) {
        self.inner.borrow_mut().mode = Some(mode);
    }
}
