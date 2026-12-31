#![cfg(all(windows, feature = "com"))]
#![allow(unsafe_code, non_snake_case)]

//! Lazily-created candidate window plus the focused-range anchor lookup.

use windows::Win32::Foundation::{BOOL, RECT};
use windows::Win32::UI::TextServices::{ITfContext, ITfRange};

use ferrite_config::Theme;
use ferrite_tsf::CandidateItem;
use ferrite_tsf_host::Rect;

use super::{cursor_anchor, CandidateWindow, ClickHandler};

/// Screen rectangle of `range` in the active view of `context`, if available.
pub fn anchor_for_range(context: &ITfContext, ec: u32, range: &ITfRange) -> Option<Rect> {
    let view = unsafe { context.GetActiveView().ok()? };
    let mut rect = RECT::default();
    let mut clipped = BOOL(0);
    // SAFETY: `ec` is the active edit cookie and `range` belongs to `context`.
    unsafe { view.GetTextExt(ec, range, &mut rect, &mut clipped).ok()? };
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    Some(Rect::new(rect.left, rect.top, rect.right, rect.bottom))
}

/// Owns the candidate window instance and creates it on first use.
pub struct WindowPresenter {
    theme: Theme,
    click_handler: ClickHandler,
    window: Option<CandidateWindow>,
}

impl WindowPresenter {
    pub fn new(theme: Theme, click_handler: ClickHandler) -> Self {
        Self {
            theme,
            click_handler,
            window: None,
        }
    }

    /// Show the candidates at `anchor` (falling back to the mouse cursor).
    pub fn show(
        &mut self,
        candidates: &[CandidateItem],
        page: usize,
        page_count: usize,
        anchor: Option<Rect>,
        highlighted: usize,
    ) {
        if candidates.is_empty() {
            self.hide();
            return;
        }
        let Some(anchor) = anchor.or_else(cursor_anchor) else {
            self.hide();
            return;
        };
        if self.window.is_none() {
            self.window = CandidateWindow::new(self.theme, std::rc::Rc::clone(&self.click_handler));
        }
        if let Some(window) = self.window.as_mut() {
            window.update(candidates, page, page_count, anchor, highlighted);
        }
    }

    pub fn hide(&mut self) {
        if let Some(window) = self.window.as_mut() {
            window.hide();
        }
    }
}
