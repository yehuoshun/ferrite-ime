use ferrite_core::Engine;

/// Input mode exposed by the platform adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Chinese,
    English,
}

impl InputMode {
    fn toggled(self) -> Self {
        match self {
            Self::Chinese => Self::English,
            Self::English => Self::Chinese,
        }
    }
}

/// Keyboard events understood by the TSF adapter boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    Character(char),
    Digit(u8),
    Backspace,
    Escape,
    Shift,
    PageUp,
    PageDown,
    Space,
    Enter,
    Up,
    Down,
    Left,
    Right,
    /// A punctuation key; `chinese` is the full-width form used in Chinese mode.
    Punctuation {
        ascii: char,
        chinese: char,
    },
}

/// A candidate copied out of the core for a platform-owned UI snapshot.
///
/// `index` is page-local (`1..=candidate_limit`); the core index adds the page offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateItem {
    pub index: usize,
    pub text: String,
}

/// Effects for the Windows TSF host to apply to the focused text context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterEffect {
    None,
    ClearComposition,
    UpdateComposition {
        text: String,
        candidates: Vec<CandidateItem>,
        /// 1-based current candidate page; always at least 1.
        page: usize,
        /// Total candidate pages; at least 1 while composing.
        page_count: usize,
        /// Zero-based index of the highlighted candidate within this page.
        highlighted: usize,
    },
    Commit(String),
    ModeChanged {
        mode: InputMode,
        clear_composition: bool,
    },
}

/// Platform-neutral state machine used by a future Windows TSF text service.
#[derive(Debug)]
pub struct TsfAdapter {
    engine: Engine,
    mode: InputMode,
    candidate_limit: usize,
    selection_count: u64,
    page: usize,
    highlighted: usize,
}

impl TsfAdapter {
    pub fn new(engine: Engine, candidate_limit: usize) -> Self {
        Self {
            engine,
            mode: InputMode::Chinese,
            candidate_limit: candidate_limit.max(1),
            selection_count: 0,
            page: 0,
            highlighted: 0,
        }
    }

    pub fn with_default_engine(candidate_limit: usize) -> Self {
        Self::new(Engine::with_default_dictionary(), candidate_limit)
    }

    pub fn mode(&self) -> InputMode {
        self.mode
    }

    pub fn composition(&self) -> &str {
        self.engine.composition()
    }

    /// 核心引擎持有的学习数据（用于持久化）。
    pub fn learning(&self) -> &ferrite_core::LearningStore {
        self.engine.learning()
    }

    /// 已成功提交的选词次数，供宿主判断何时需要落盘。
    pub fn selection_count(&self) -> u64 {
        self.selection_count
    }

    pub fn handle_key(&mut self, event: KeyEvent) -> AdapterEffect {
        match event {
            KeyEvent::Shift => {
                self.mode = self.mode.toggled();
                self.page = 0;
                self.engine.clear();
                AdapterEffect::ModeChanged {
                    mode: self.mode,
                    clear_composition: true,
                }
            }
            KeyEvent::Escape => {
                self.reset_page();
                self.engine.clear();
                AdapterEffect::ClearComposition
            }
            KeyEvent::Backspace => {
                self.reset_page();
                self.update_after_input(|engine| {
                    engine.backspace();
                })
            }
            KeyEvent::Character(character) if self.mode == InputMode::English => {
                self.reset_page();
                AdapterEffect::Commit(character.to_string())
            }
            KeyEvent::Character(character) => {
                self.reset_page();
                self.update_after_input(|engine| {
                    engine.input(character);
                })
            }
            KeyEvent::Digit(digit) if self.mode == InputMode::Chinese => {
                self.select_candidate(digit)
            }
            KeyEvent::Digit(digit) => {
                self.reset_page();
                char::from_digit(u32::from(digit), 10).map_or(AdapterEffect::None, |character| {
                    AdapterEffect::Commit(character.to_string())
                })
            }
            KeyEvent::PageUp => self.page_by(-1),
            KeyEvent::PageDown => self.page_by(1),
            KeyEvent::Space | KeyEvent::Enter => self
                .take_composition()
                .map_or(AdapterEffect::None, AdapterEffect::Commit),
            KeyEvent::Up | KeyEvent::Left => self.move_highlight(-1),
            KeyEvent::Down | KeyEvent::Right => self.move_highlight(1),
            KeyEvent::Punctuation { chinese, .. } if self.mode == InputMode::Chinese => {
                if let Some(text) = self.take_composition() {
                    AdapterEffect::Commit(format!("{text}{chinese}"))
                } else {
                    AdapterEffect::Commit(chinese.to_string())
                }
            }
            KeyEvent::Punctuation { .. } => AdapterEffect::None,
        }
    }

    fn reset_page(&mut self) {
        self.page = 0;
        self.highlighted = 0;
    }

    fn update_after_input(&mut self, update: impl FnOnce(&mut Engine)) -> AdapterEffect {
        update(&mut self.engine);
        self.composition_effect()
    }

    fn composition_effect(&self) -> AdapterEffect {
        let text = self.engine.composition();
        if text.is_empty() {
            return AdapterEffect::ClearComposition;
        }
        let candidates = self.engine.candidates();
        let page_count = candidates.len().max(1).div_ceil(self.candidate_limit);
        let page = self.page.min(page_count - 1);
        let start = page * self.candidate_limit;
        let highlight = self.highlighted.min(candidates.len().saturating_sub(1));
        let highlighted = highlight
            .saturating_sub(start)
            .min(self.candidate_limit - 1);
        let items = candidates
            .iter()
            .skip(start)
            .take(self.candidate_limit)
            .enumerate()
            .map(|(offset, candidate)| CandidateItem {
                index: offset + 1,
                text: candidate.text().to_owned(),
            })
            .collect();
        AdapterEffect::UpdateComposition {
            text: text.to_owned(),
            candidates: items,
            page: page + 1,
            page_count,
            highlighted,
        }
    }

    fn page_by(&mut self, delta: isize) -> AdapterEffect {
        if self.engine.composition().is_empty() {
            return AdapterEffect::None;
        }
        let page_count = self
            .engine
            .candidates()
            .len()
            .max(1)
            .div_ceil(self.candidate_limit);
        let current = self.page.min(page_count - 1);
        self.page = if delta < 0 {
            current.saturating_sub(1)
        } else {
            (current + 1).min(page_count - 1)
        };
        self.highlighted = self.page * self.candidate_limit;
        self.composition_effect()
    }

    fn take_composition(&mut self) -> Option<String> {
        let count = self.engine.candidates().len();
        if count > 0 {
            let index = self.highlighted.min(count - 1);
            if let Some(word) = self.engine.select(index) {
                self.selection_count = self.selection_count.saturating_add(1);
                self.reset_page();
                return Some(word);
            }
        }
        let raw = self.engine.composition().to_owned();
        if raw.is_empty() {
            return None;
        }
        self.engine.clear();
        self.reset_page();
        Some(raw)
    }

    fn move_highlight(&mut self, delta: isize) -> AdapterEffect {
        if self.engine.composition().is_empty() {
            return AdapterEffect::None;
        }
        let count = self.engine.candidates().len();
        if count > 0 {
            let current = self.highlighted.min(count - 1);
            self.highlighted = if delta < 0 {
                current.saturating_sub(1)
            } else {
                (current + 1).min(count - 1)
            };
            self.page = self.highlighted / self.candidate_limit;
        }
        self.composition_effect()
    }

    fn select_candidate(&mut self, digit: u8) -> AdapterEffect {
        if !(1..=9).contains(&digit) {
            return AdapterEffect::None;
        }
        let offset_in_page = usize::from(digit - 1);
        if offset_in_page >= self.candidate_limit {
            return AdapterEffect::None;
        }
        let index = self.page * self.candidate_limit + offset_in_page;
        match self
            .engine
            .select(index)
            .map_or(AdapterEffect::None, AdapterEffect::Commit)
        {
            AdapterEffect::None => AdapterEffect::None,
            commit => {
                self.selection_count = self.selection_count.saturating_add(1);
                self.reset_page();
                commit
            }
        }
    }
}

#[cfg(test)]
mod tests;
