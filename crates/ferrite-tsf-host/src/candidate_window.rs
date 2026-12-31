//! Platform-neutral layout, hit-test and palette model for the candidate window.

use ferrite_config::Theme;

/// Screen-space rectangle in physical pixels (`right`/`bottom` are exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }
}

/// Colors as `COLORREF` (`0x00BBGGRR`); the platform layer paints them directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateWindowTheme {
    pub background: u32,
    pub foreground: u32,
    pub highlight_background: u32,
    pub highlight_foreground: u32,
    pub border: u32,
}

impl CandidateWindowTheme {
    pub const LIGHT: Self = Self {
        background: 0x00ff_ffff,
        foreground: 0x001e_1e1e,
        highlight_background: 0x00eb_6325,
        highlight_foreground: 0x00ff_ffff,
        border: 0x00b0_b0b0,
    };

    pub const DARK: Self = Self {
        background: 0x0020_2020,
        foreground: 0x00f0_f0f0,
        highlight_background: 0x00eb_6325,
        highlight_foreground: 0x00ff_ffff,
        border: 0x0060_6060,
    };

    /// Resolve the configured theme against the current system light/dark state.
    pub fn for_theme(theme: Theme, system_dark: bool) -> Self {
        match theme {
            Theme::Light => Self::LIGHT,
            Theme::Dark => Self::DARK,
            Theme::System if system_dark => Self::DARK,
            Theme::System => Self::LIGHT,
        }
    }
}

/// Fixed spacing metrics; text widths are measured by the platform layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateWindowMetrics {
    pub padding: i32,
    pub item_gap: i32,
    pub item_height: i32,
    pub page_gap: i32,
    pub anchor_offset: i32,
    pub screen_margin: i32,
}

impl Default for CandidateWindowMetrics {
    fn default() -> Self {
        Self {
            padding: 8,
            item_gap: 4,
            item_height: 28,
            page_gap: 12,
            anchor_offset: 4,
            screen_margin: 8,
        }
    }
}

/// Absolute screen-space geometry for one candidate page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateWindowLayout {
    pub bounds: Rect,
    pub items: Vec<Rect>,
    pub page: Rect,
}

impl CandidateWindowLayout {
    /// Lay candidates out in a single row anchored below `anchor`, flipping above it
    /// when the window would leave `work_area`, then clamping inside the work area.
    pub fn compute(
        anchor: Rect,
        work_area: Rect,
        item_widths: &[i32],
        page_width: i32,
        page_count: usize,
        metrics: &CandidateWindowMetrics,
    ) -> Self {
        let items_width: i32 = item_widths.iter().copied().sum::<i32>()
            + metrics.item_gap.max(0) * item_widths.len().saturating_sub(1) as i32;
        let page_block = if page_count > 1 {
            metrics.page_gap.max(0) + page_width.max(0)
        } else {
            0
        };
        let width = (metrics.padding.max(0) * 2 + items_width + page_block).max(1);
        let height = (metrics.padding.max(0) * 2 + metrics.item_height.max(0)).max(1);
        let margin = metrics.screen_margin.max(0);

        let min_left = work_area.left + margin;
        let max_left = work_area.right - margin - width;
        let left = clamp(anchor.left, min_left, max_left.max(min_left));

        let below = anchor.bottom + metrics.anchor_offset;
        let above = anchor.top - metrics.anchor_offset - height;
        let top = if below + height <= work_area.bottom - margin {
            below
        } else if above >= work_area.top + margin {
            above
        } else {
            clamp(
                below,
                work_area.top + margin,
                work_area.bottom - margin - height,
            )
        };
        let min_top = work_area.top + margin;
        let max_top = work_area.bottom - margin - height;
        let top = clamp(top, min_top, max_top.max(min_top));

        let bounds = Rect::new(left, top, left + width, top + height);
        let mut x = bounds.left + metrics.padding.max(0);
        let y = bounds.top + metrics.padding.max(0);
        let items = item_widths
            .iter()
            .map(|item_width| {
                let rect = Rect::new(
                    x,
                    y,
                    x + (*item_width).max(0),
                    y + metrics.item_height.max(0),
                );
                x = rect.right + metrics.item_gap.max(0);
                rect
            })
            .collect();
        let page_left = x - metrics.item_gap.max(0) + metrics.page_gap.max(0);
        let page = Rect::new(
            page_left,
            y,
            page_left + page_width.max(0),
            y + metrics.item_height.max(0),
        );
        Self {
            bounds,
            items,
            page,
        }
    }

    /// Return the page-local candidate index under screen point `(x, y)`.
    pub fn hit_test(&self, x: i32, y: i32) -> Option<usize> {
        self.items
            .iter()
            .position(|rect| x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom)
    }
}

fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max)
}

#[cfg(test)]
mod tests;
