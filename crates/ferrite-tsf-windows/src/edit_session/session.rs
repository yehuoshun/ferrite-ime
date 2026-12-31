#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! Edit-session COM object and the action planning it executes.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use windows::core::{Error, Interface};
use windows::Win32::UI::TextServices::{
    ITfCompositionSink as TfCompositionSink, ITfContext, ITfContextComposition, ITfRange,
    TF_DEFAULT_SELECTION, TF_E_DISCONNECTED, TF_SELECTION,
};

use crate::candidate_window::{anchor_for_range, cursor_anchor};
use crate::tsf_bindings::{ITfCompositionSink, ITfCompositionSink_Impl};

use super::Inner;

#[path = "bindings.rs"]
mod bindings;
pub(super) use bindings::ITfEditSession;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EditOperation {
    UpdateComposition { text: Vec<u16> },
    Commit { text: Vec<u16> },
    ClearComposition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EditAction {
    None,
    StartComposition,
    UpdateComposition,
    ReplaceComposition,
    InsertAtSelection,
    ClearAndEnd,
}

pub(super) fn plan_action(operation: &EditOperation, has_composition: bool) -> EditAction {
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

pub(super) fn to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Minimal `ITfCompositionSink` implementation passed to `StartComposition`.
#[windows::core::implement(ITfCompositionSink)]
struct CompositionSink;

impl ITfCompositionSink_Impl for CompositionSink_Impl {
    unsafe fn OnCompositionTerminated(
        &self,
        ecwrite: u32,
        _pcomposition: *mut c_void,
    ) -> windows::core::Result<()> {
        crate::debug_log::log(&format!("OnCompositionTerminated ec={ecwrite}"));
        Ok(())
    }
}

fn disconnected() -> Error {
    Error::from_hresult(TF_E_DISCONNECTED)
}

#[windows::core::implement(ITfEditSession)]
pub(super) struct TextEditSession {
    inner: Rc<RefCell<Inner>>,
    operation: EditOperation,
}

impl TextEditSession {
    pub(super) fn new(inner: Rc<RefCell<Inner>>, operation: EditOperation) -> Self {
        Self { inner, operation }
    }

    fn apply(&self, ec: u32) -> windows::core::Result<()> {
        let (context, composition) = {
            let state = self.inner.borrow();
            (state.context.clone(), state.composition.clone())
        };
        let context = context.ok_or_else(disconnected)?;
        let action = plan_action(&self.operation, composition.is_some());
        crate::debug_log::log(&format!(
            "DoEditSession apply ec={ec} action={action:?} has_composition={}",
            composition.is_some()
        ));
        // SAFETY: `ec` comes from TSF inside `DoEditSession`; handles belong to `context`.
        unsafe {
            match action {
                EditAction::None => {}
                EditAction::StartComposition => {
                    let range = current_selection_range(&context, ec)?;
                    let context_composition: ITfContextComposition = match context.cast() {
                        Ok(composition) => composition,
                        Err(error) => {
                            crate::debug_log::log(&format!(
                                "context.cast<ITfContextComposition> failed: {error:?}"
                            ));
                            return Err(error);
                        }
                    };
                    let local_sink: ITfCompositionSink = CompositionSink.into();
                    let sink: TfCompositionSink = match local_sink.cast() {
                        Ok(sink) => sink,
                        Err(error) => {
                            crate::debug_log::log(&format!("sink.cast failed: {error:?}"));
                            return Err(error);
                        }
                    };
                    let composition = match context_composition.StartComposition(ec, &range, &sink)
                    {
                        Ok(composition) => composition,
                        Err(error) => {
                            crate::debug_log::log(&format!("StartComposition failed: {error:?}"));
                            return Err(error);
                        }
                    };
                    crate::debug_log::log("StartComposition returned composition");
                    let composition_range = composition.GetRange()?;
                    crate::debug_log::log("composition.GetRange ok");
                    if let Err(error) =
                        composition_range.SetText(ec, 0, operation_text(&self.operation))
                    {
                        crate::debug_log::log(&format!("composition SetText failed: {error:?}"));
                        let _ = composition.EndComposition(ec);
                        return Err(error);
                    }
                    self.inner.borrow_mut().composition = Some(composition);
                    crate::debug_log::log("StartComposition ok");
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
        let (candidates, page, page_count, highlighted, composition_handle) = {
            let state = self.inner.borrow();
            (
                state.candidates.clone(),
                state.page,
                state.page_count,
                state.highlighted,
                state.composition.clone(),
            )
        };
        match action {
            EditAction::StartComposition | EditAction::UpdateComposition => {
                let range = composition_handle.and_then(|c| unsafe { c.GetRange().ok() });
                let anchor = range
                    .and_then(|range| anchor_for_range(&context, ec, &range))
                    .or_else(cursor_anchor);
                self.inner.borrow_mut().window.show(
                    &candidates,
                    page,
                    page_count,
                    anchor,
                    highlighted,
                );
            }
            _ => self.inner.borrow_mut().window.hide(),
        }
        Ok(())
    }
}

fn current_selection_range(context: &ITfContext, ec: u32) -> windows::core::Result<ITfRange> {
    let mut selection = TF_SELECTION::default();
    let mut fetched = 0u32;
    // SAFETY: `ec` is the active edit cookie from `DoEditSession`.
    let result = unsafe {
        context.GetSelection(
            ec,
            TF_DEFAULT_SELECTION,
            std::slice::from_mut(&mut selection),
            &mut fetched,
        )
    };
    crate::debug_log::log(&format!(
        "GetSelection -> {result:?} fetched={fetched} has_range={}",
        selection.range.is_some()
    ));
    result?;
    let range = std::mem::ManuallyDrop::into_inner(selection.range);
    range.ok_or_else(disconnected)
}
