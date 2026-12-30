use ferrite_tsf::{AdapterEffect, CandidateItem, InputMode, KeyEvent, TsfAdapter};

/// Lifecycle states required before a text service can consume keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostLifecycle {
    Created,
    Registered,
    Focused,
    Suspended,
    Shutdown,
}

/// Errors returned when the Windows host lifecycle is used out of order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostError {
    AlreadyRegistered,
    NotRegistered,
    NotFocused,
    AlreadyShutdown,
}

/// Operations a platform text context must provide to apply adapter effects.
pub trait TextServiceContext {
    fn update_composition(&mut self, text: &str, candidates: &[CandidateItem]);
    fn clear_composition(&mut self);
    fn commit_text(&mut self, text: &str);
    fn mode_changed(&mut self, mode: InputMode);
}

/// Result of dispatching a key through the TSF host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchResult {
    pub consumed: bool,
    pub effect: AdapterEffect,
}

/// Platform-neutral host façade for a future Windows TSF text service.
#[derive(Debug)]
pub struct TsfHost<C> {
    adapter: TsfAdapter,
    context: C,
    lifecycle: HostLifecycle,
}

impl<C: TextServiceContext> TsfHost<C> {
    pub fn new(context: C, candidate_limit: usize) -> Self {
        Self {
            adapter: TsfAdapter::with_default_engine(candidate_limit),
            context,
            lifecycle: HostLifecycle::Created,
        }
    }

    pub fn lifecycle(&self) -> HostLifecycle {
        self.lifecycle
    }

    pub fn context(&self) -> &C {
        &self.context
    }

    pub fn context_mut(&mut self) -> &mut C {
        &mut self.context
    }

    pub fn register(&mut self) -> Result<(), HostError> {
        match self.lifecycle {
            HostLifecycle::Created | HostLifecycle::Suspended => {
                self.lifecycle = HostLifecycle::Registered;
                Ok(())
            }
            HostLifecycle::Registered | HostLifecycle::Focused => Err(HostError::AlreadyRegistered),
            HostLifecycle::Shutdown => Err(HostError::AlreadyShutdown),
        }
    }

    pub fn focus(&mut self) -> Result<(), HostError> {
        match self.lifecycle {
            HostLifecycle::Registered => {
                self.lifecycle = HostLifecycle::Focused;
                Ok(())
            }
            HostLifecycle::Created | HostLifecycle::Suspended => Err(HostError::NotRegistered),
            HostLifecycle::Focused => Ok(()),
            HostLifecycle::Shutdown => Err(HostError::AlreadyShutdown),
        }
    }

    pub fn suspend(&mut self) -> Result<(), HostError> {
        match self.lifecycle {
            HostLifecycle::Focused | HostLifecycle::Registered => {
                self.adapter.handle_key(KeyEvent::Escape);
                self.context.clear_composition();
                self.lifecycle = HostLifecycle::Suspended;
                Ok(())
            }
            HostLifecycle::Created => Err(HostError::NotRegistered),
            HostLifecycle::Suspended => Ok(()),
            HostLifecycle::Shutdown => Err(HostError::AlreadyShutdown),
        }
    }

    pub fn shutdown(&mut self) -> Result<(), HostError> {
        if self.lifecycle == HostLifecycle::Shutdown {
            return Err(HostError::AlreadyShutdown);
        }
        self.adapter.handle_key(KeyEvent::Escape);
        self.context.clear_composition();
        self.lifecycle = HostLifecycle::Shutdown;
        Ok(())
    }
}

impl<C: TextServiceContext> TsfHost<C> {
    pub fn handle_key(&mut self, event: KeyEvent) -> Result<DispatchResult, HostError> {
        if self.lifecycle != HostLifecycle::Focused {
            return Err(if self.lifecycle == HostLifecycle::Shutdown {
                HostError::AlreadyShutdown
            } else {
                HostError::NotFocused
            });
        }

        let effect = self.adapter.handle_key(event);
        apply_effect(&mut self.context, &effect);
        let consumed = !matches!(effect, AdapterEffect::None);
        Ok(DispatchResult { consumed, effect })
    }
}

fn apply_effect<C: TextServiceContext>(context: &mut C, effect: &AdapterEffect) {
    match effect {
        AdapterEffect::None => {}
        AdapterEffect::ClearComposition => context.clear_composition(),
        AdapterEffect::UpdateComposition { text, candidates } => {
            context.update_composition(text, candidates)
        }
        AdapterEffect::Commit(text) => {
            context.commit_text(text);
            context.clear_composition();
        }
        AdapterEffect::ModeChanged {
            mode,
            clear_composition,
        } => {
            context.mode_changed(*mode);
            if *clear_composition {
                context.clear_composition();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HostError, HostLifecycle, TextServiceContext, TsfHost};
    use ferrite_tsf::{CandidateItem, InputMode, KeyEvent};

    #[derive(Debug, Default, PartialEq, Eq)]
    struct FakeContext {
        composition: String,
        candidates: Vec<CandidateItem>,
        committed: Vec<String>,
        mode: Option<InputMode>,
    }

    impl TextServiceContext for FakeContext {
        fn update_composition(&mut self, text: &str, candidates: &[CandidateItem]) {
            self.composition = text.to_owned();
            self.candidates = candidates.to_vec();
        }

        fn clear_composition(&mut self) {
            self.composition.clear();
            self.candidates.clear();
        }

        fn commit_text(&mut self, text: &str) {
            self.committed.push(text.to_owned());
        }

        fn mode_changed(&mut self, mode: InputMode) {
            self.mode = Some(mode);
        }
    }

    fn focused_host() -> TsfHost<FakeContext> {
        let mut host = TsfHost::new(FakeContext::default(), 5);
        host.register().expect("created hosts register");
        host.focus().expect("registered hosts focus");
        host
    }

    #[test]
    fn lifecycle_blocks_keys_until_context_is_focused() {
        let mut host = TsfHost::new(FakeContext::default(), 5);
        assert_eq!(host.lifecycle(), HostLifecycle::Created);
        assert_eq!(
            host.handle_key(KeyEvent::Character('n')),
            Err(HostError::NotFocused)
        );
        host.register().expect("created hosts register");
        assert_eq!(host.lifecycle(), HostLifecycle::Registered);
        host.focus().expect("registered hosts focus");
        assert!(host.handle_key(KeyEvent::Character('n')).is_ok());
    }

    #[test]
    fn host_applies_nihao_commit_to_text_context() {
        let mut host = focused_host();
        for character in "nihao".chars() {
            host.handle_key(KeyEvent::Character(character))
                .expect("focused host accepts keys");
        }
        let result = host
            .handle_key(KeyEvent::Digit(1))
            .expect("candidate selection succeeds");
        assert!(result.consumed);
        assert_eq!(host.context().committed, vec!["你好"]);
        assert!(host.context().composition.is_empty());
    }

    #[test]
    fn suspend_clears_composition_and_requires_refocus() {
        let mut host = focused_host();
        host.handle_key(KeyEvent::Character('n'))
            .expect("focused host accepts keys");
        host.suspend().expect("focused host suspends");
        assert_eq!(host.lifecycle(), HostLifecycle::Suspended);
        assert!(host.context().composition.is_empty());
        assert_eq!(
            host.handle_key(KeyEvent::Character('i')),
            Err(HostError::NotFocused)
        );
    }

    #[test]
    fn shift_forwards_mode_change_and_clears_context() {
        let mut host = focused_host();
        host.handle_key(KeyEvent::Character('n'))
            .expect("focused host accepts keys");
        host.handle_key(KeyEvent::Shift)
            .expect("focused host accepts mode changes");
        assert_eq!(host.context().mode, Some(InputMode::English));
        assert!(host.context().composition.is_empty());
    }
}
