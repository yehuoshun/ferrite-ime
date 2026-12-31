use ferrite_core::{Candidate, Engine};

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
}

/// A candidate copied out of the core for a platform-owned UI snapshot.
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
}

impl TsfAdapter {
    pub fn new(engine: Engine, candidate_limit: usize) -> Self {
        Self {
            engine,
            mode: InputMode::Chinese,
            candidate_limit,
            selection_count: 0,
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
                self.engine.clear();
                AdapterEffect::ModeChanged {
                    mode: self.mode,
                    clear_composition: true,
                }
            }
            KeyEvent::Escape => {
                self.engine.clear();
                AdapterEffect::ClearComposition
            }
            KeyEvent::Backspace => self.update_after_input(|engine| {
                engine.backspace();
            }),
            KeyEvent::Character(character) if self.mode == InputMode::English => {
                AdapterEffect::Commit(character.to_string())
            }
            KeyEvent::Character(character) => self.update_after_input(|engine| {
                engine.input(character);
            }),
            KeyEvent::Digit(digit) if self.mode == InputMode::Chinese => {
                self.select_candidate(digit)
            }
            KeyEvent::Digit(digit) => char::from_digit(u32::from(digit), 10)
                .map_or(AdapterEffect::None, |character| {
                    AdapterEffect::Commit(character.to_string())
                }),
        }
    }

    fn update_after_input(&mut self, update: impl FnOnce(&mut Engine)) -> AdapterEffect {
        update(&mut self.engine);
        if self.engine.composition().is_empty() {
            AdapterEffect::ClearComposition
        } else {
            AdapterEffect::UpdateComposition {
                text: self.engine.composition().to_owned(),
                candidates: snapshot_candidates(self.engine.candidates(), self.candidate_limit),
            }
        }
    }

    fn select_candidate(&mut self, digit: u8) -> AdapterEffect {
        if !(1..=9).contains(&digit) {
            return AdapterEffect::None;
        }
        let index = usize::from(digit - 1);
        if index >= self.candidate_limit {
            return AdapterEffect::None;
        }
        match self
            .engine
            .select(index)
            .map_or(AdapterEffect::None, AdapterEffect::Commit)
        {
            AdapterEffect::None => AdapterEffect::None,
            commit => {
                self.selection_count = self.selection_count.saturating_add(1);
                commit
            }
        }
    }
}

fn snapshot_candidates(candidates: &[Candidate], limit: usize) -> Vec<CandidateItem> {
    candidates
        .iter()
        .take(limit)
        .enumerate()
        .map(|(index, candidate)| CandidateItem {
            index: index + 1,
            text: candidate.text().to_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{AdapterEffect, InputMode, KeyEvent, TsfAdapter};

    #[test]
    fn chinese_keys_update_composition_and_candidates() {
        let mut adapter = TsfAdapter::with_default_engine(5);
        assert_eq!(
            adapter.handle_key(KeyEvent::Character('n')),
            AdapterEffect::UpdateComposition {
                text: "n".to_owned(),
                candidates: vec![],
            }
        );
        for character in "ihao".chars() {
            adapter.handle_key(KeyEvent::Character(character));
        }
        assert_eq!(adapter.composition(), "nihao");
        assert_eq!(
            adapter.handle_key(KeyEvent::Digit(1)),
            AdapterEffect::Commit("你好".to_owned())
        );
        assert!(adapter.composition().is_empty());
    }

    #[test]
    fn selection_count_and_learning_track_only_committed_selections() {
        let mut adapter = TsfAdapter::with_default_engine(5);
        assert_eq!(adapter.selection_count(), 0);
        adapter.handle_key(KeyEvent::Digit(1));
        assert_eq!(adapter.selection_count(), 0);
        for character in "nihao".chars() {
            adapter.handle_key(KeyEvent::Character(character));
        }
        adapter.handle_key(KeyEvent::Digit(9));
        assert_eq!(adapter.selection_count(), 0);
        adapter.handle_key(KeyEvent::Digit(1));
        assert_eq!(adapter.selection_count(), 1);
        assert_eq!(adapter.learning().frequency("你好"), 1);
    }

    #[test]
    fn shift_toggles_mode_and_english_characters_commit_directly() {
        let mut adapter = TsfAdapter::with_default_engine(5);
        assert_eq!(
            adapter.handle_key(KeyEvent::Shift),
            AdapterEffect::ModeChanged {
                mode: InputMode::English,
                clear_composition: true,
            }
        );
        assert_eq!(
            adapter.handle_key(KeyEvent::Character('A')),
            AdapterEffect::Commit("A".to_owned())
        );
        assert_eq!(adapter.mode(), InputMode::English);
    }

    #[test]
    fn shift_clears_an_active_composition_before_switching_modes() {
        let mut adapter = TsfAdapter::with_default_engine(5);
        for character in "ni".chars() {
            adapter.handle_key(KeyEvent::Character(character));
        }

        assert_eq!(
            adapter.handle_key(KeyEvent::Shift),
            AdapterEffect::ModeChanged {
                mode: InputMode::English,
                clear_composition: true,
            }
        );
        assert!(adapter.composition().is_empty());
    }

    #[test]
    fn escape_clears_composition_and_backspace_refreshes_candidates() {
        let mut adapter = TsfAdapter::with_default_engine(5);
        for character in "ni".chars() {
            adapter.handle_key(KeyEvent::Character(character));
        }
        assert_eq!(adapter.composition(), "ni");
        assert!(matches!(
            adapter.handle_key(KeyEvent::Backspace),
            AdapterEffect::UpdateComposition { text, .. } if text == "n"
        ));
        assert_eq!(
            adapter.handle_key(KeyEvent::Escape),
            AdapterEffect::ClearComposition
        );
        assert!(adapter.composition().is_empty());
    }

    #[test]
    fn candidate_limit_controls_numeric_selection() {
        let mut adapter = TsfAdapter::with_default_engine(1);
        for character in "nihao".chars() {
            adapter.handle_key(KeyEvent::Character(character));
        }
        assert_eq!(adapter.handle_key(KeyEvent::Digit(2)), AdapterEffect::None);
        assert_eq!(
            adapter.handle_key(KeyEvent::Digit(1)),
            AdapterEffect::Commit("你好".to_owned())
        );
    }
}
