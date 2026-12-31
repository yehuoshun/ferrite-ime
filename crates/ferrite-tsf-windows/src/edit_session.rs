#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! `ITfContext`-backed [`TextServiceContext`] applying edits through TSF edit sessions.
//! COM calls stay in this module; the rest of the crate remains safe Rust.

use std::cell::RefCell;
use std::rc::Rc;

use windows::core::{Error, Interface};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfContext, ITfContextComposition, ITfRange,
    TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_DEFAULT_SELECTION, TF_ES_READWRITE, TF_ES_SYNC,
    TF_E_DISCONNECTED, TF_SELECTION,
};

use ferrite_tsf::{CandidateItem, InputMode};
use ferrite_tsf_host::TextServiceContext;

mod bindings;
use bindings::ITfEditSession;

#[derive(Debug, Clone, PartialEq, Eq)]
enum EditOperation {
    UpdateComposition { text: Vec<u16> },
    Commit { text: Vec<u16> },
    ClearComposition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditAction {
    None,
    StartComposition,
    UpdateComposition,
    ReplaceComposition,
    InsertAtSelection,
    ClearAndEnd,
}

fn plan_action(operation: &EditOperation, has_composition: bool) -> EditAction {
    match (operation, has_composition) {
        (EditOperation::UpdateComposition { .. }, true) => EditAction::UpdateComposition,
        (EditOperation::UpdateComposition { .. }, false) => EditAction::StartComposition,
        (EditOperation::Commit { .. }, true) => EditAction::ReplaceComposition,
        (EditOperation::Commit { .. }, false) => EditAction::InsertAtSelection,
        (EditOperation::ClearComposition, true) => EditAction::ClearAndEnd,
        (EditOperation::ClearComposition, false) => EditAction::None,
    }
}

fn operation_text(operation: &EditOperation) -> &[u16] {
    match operation {
        EditOperation::UpdateComposition { text } | EditOperation::Commit { text } => text,
        EditOperation::ClearComposition => &[],
    }
}

fn to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn disconnected() -> Error {
    Error::from_hresult(TF_E_DISCONNECTED)
}

#[derive(Default)]
struct Inner {
    thread_id: u32,
    context: Option<ITfContext>,
    composition: Option<ITfComposition>,
    candidates: Vec<CandidateItem>,
    mode: Option<InputMode>,
    last_error: Option<i32>,
}

impl Inner {
    fn record(&mut self, code: i32) {
        if code < 0 {
            self.last_error = Some(code);
        }
    }
}

/// TSF text context that mutates the focused `ITfContext` via edit sessions.
#[derive(Clone, Default)]
pub struct TsfEditSessionContext {
    inner: Rc<RefCell<Inner>>,
}

impl TsfEditSessionContext {
    pub fn new() -> Self {
        Self::default()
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
    }

    pub fn detach_context(&mut self) {
        let mut state = self.inner.borrow_mut();
        state.context = None;
        state.composition = None;
        state.candidates.clear();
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
            Ok(hresult) => self.inner.borrow_mut().record(hresult.0),
            Err(error) => self.inner.borrow_mut().record(error.code().0),
        }
    }
}

impl TextServiceContext for TsfEditSessionContext {
    fn update_composition(&mut self, text: &str, candidates: &[CandidateItem]) {
        {
            let mut state = self.inner.borrow_mut();
            state.candidates.clear();
            state.candidates.extend_from_slice(candidates);
        }
        self.request_edit(EditOperation::UpdateComposition {
            text: to_utf16(text),
        });
    }

    fn clear_composition(&mut self) {
        let has_composition = {
            let mut state = self.inner.borrow_mut();
            state.candidates.clear();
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

#[windows::core::implement(ITfEditSession)]
struct TextEditSession {
    inner: Rc<RefCell<Inner>>,
    operation: EditOperation,
}

impl TextEditSession {
    fn new(inner: Rc<RefCell<Inner>>, operation: EditOperation) -> Self {
        Self { inner, operation }
    }

    fn apply(&self, ec: u32) -> windows::core::Result<()> {
        let (context, composition) = {
            let state = self.inner.borrow();
            (state.context.clone(), state.composition.clone())
        };
        let context = context.ok_or_else(disconnected)?;
        let action = plan_action(&self.operation, composition.is_some());
        // SAFETY: `ec` comes from TSF inside `DoEditSession`; handles belong to `context`.
        unsafe {
            match action {
                EditAction::None => {}
                EditAction::StartComposition => {
                    let range = current_selection_range(&context, ec)?;
                    let context_composition: ITfContextComposition = context.cast()?;
                    let composition = context_composition.StartComposition(
                        ec,
                        &range,
                        None::<&ITfCompositionSink>,
                    )?;
                    let composition_range = composition.GetRange()?;
                    if let Err(error) =
                        composition_range.SetText(ec, 0, operation_text(&self.operation))
                    {
                        let _ = composition.EndComposition(ec);
                        return Err(error);
                    }
                    self.inner.borrow_mut().composition = Some(composition);
                }
                EditAction::UpdateComposition => {
                    let composition = composition.ok_or_else(disconnected)?;
                    let range = composition.GetRange()?;
                    range.SetText(ec, 0, operation_text(&self.operation))?;
                }
                EditAction::ReplaceComposition => {
                    let composition = composition.ok_or_else(disconnected)?;
                    let range = composition.GetRange()?;
                    range.SetText(ec, 0, operation_text(&self.operation))?;
                    composition.EndComposition(ec)?;
                    self.inner.borrow_mut().composition = None;
                }
                EditAction::InsertAtSelection => {
                    let range = current_selection_range(&context, ec)?;
                    range.SetText(ec, 0, operation_text(&self.operation))?;
                }
                EditAction::ClearAndEnd => {
                    let composition = composition.ok_or_else(disconnected)?;
                    let range = composition.GetRange()?;
                    range.SetText(ec, 0, &[])?;
                    composition.EndComposition(ec)?;
                    self.inner.borrow_mut().composition = None;
                }
            }
        }
        Ok(())
    }
}

fn current_selection_range(context: &ITfContext, ec: u32) -> windows::core::Result<ITfRange> {
    let mut selection = TF_SELECTION::default();
    let mut fetched = 0u32;
    // SAFETY: `ec` is the active edit cookie from `DoEditSession`.
    unsafe {
        context.GetSelection(
            ec,
            TF_DEFAULT_SELECTION,
            std::slice::from_mut(&mut selection),
            &mut fetched,
        )?
    };
    let range = std::mem::ManuallyDrop::into_inner(selection.range);
    range.ok_or_else(disconnected)
}

#[cfg(test)]
mod tests;
