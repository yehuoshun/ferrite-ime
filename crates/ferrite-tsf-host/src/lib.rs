use std::path::PathBuf;

use ferrite_config::Config;
use ferrite_core::{Dictionary, Engine};
use ferrite_tsf::{AdapterEffect, CandidateItem, InputMode, KeyEvent, TsfAdapter};

mod runtime;
pub use runtime::{HostRuntime, RuntimeLoadError};

mod candidate_window;
pub use candidate_window::{
    CandidateWindowLayout, CandidateWindowMetrics, CandidateWindowTheme, Rect,
};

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
    fn update_composition(
        &mut self,
        text: &str,
        candidates: &[CandidateItem],
        page: usize,
        page_count: usize,
        highlighted: usize,
    );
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
    config: Config,
    learning_path: Option<PathBuf>,
    persisted_selections: u64,
    learning_error: Option<String>,
    runtime_warning: Option<String>,
}

impl<C: TextServiceContext> TsfHost<C> {
    pub fn new(context: C, candidate_limit: usize) -> Self {
        Self {
            adapter: TsfAdapter::with_default_engine(candidate_limit),
            context,
            lifecycle: HostLifecycle::Created,
            config: Config {
                candidate_count: candidate_limit,
                ..Config::default()
            },
            learning_path: None,
            persisted_selections: 0,
            learning_error: None,
            runtime_warning: None,
        }
    }

    /// 使用 `HostRuntime` 的配置与学习数据构建宿主。
    pub fn with_runtime(context: C, runtime: &HostRuntime) -> Self {
        let adapter = TsfAdapter::new(
            Engine::with_learning(Dictionary::with_defaults(), runtime.learning().clone()),
            runtime.candidate_limit(),
        );
        Self {
            adapter,
            context,
            lifecycle: HostLifecycle::Created,
            config: runtime.config().clone(),
            learning_path: Some(runtime.learning_path().to_path_buf()),
            persisted_selections: 0,
            learning_error: None,
            runtime_warning: runtime.load_warning().map(str::to_owned),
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

    /// 当前适配层输入模式。
    pub fn mode(&self) -> InputMode {
        self.adapter.mode()
    }

    /// 当前是否有未提交的组合串。
    pub fn is_composing(&self) -> bool {
        !self.adapter.composition().is_empty()
    }

    /// 当前宿主使用的配置（候选数量已应用于适配层）。
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// 运行时加载失败并回退默认值时记录的错误说明。
    pub fn runtime_warning(&self) -> Option<&str> {
        self.runtime_warning.as_deref()
    }

    /// 最近一次学习数据落盘失败的原因；下次保存成功后清空。
    pub fn learning_error(&self) -> Option<&str> {
        self.learning_error.as_deref()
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
        self.persist_learning();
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
        self.persist_learning();
        let consumed = !matches!(effect, AdapterEffect::None);
        Ok(DispatchResult { consumed, effect })
    }

    fn persist_learning(&mut self) {
        let selections = self.adapter.selection_count();
        if selections == self.persisted_selections {
            return;
        }
        let Some(path) = self.learning_path.as_deref() else {
            self.persisted_selections = selections;
            return;
        };
        match self.adapter.learning().save(path) {
            Ok(()) => {
                self.persisted_selections = selections;
                self.learning_error = None;
            }
            Err(error) => self.learning_error = Some(error.to_string()),
        }
    }
}

fn apply_effect<C: TextServiceContext>(context: &mut C, effect: &AdapterEffect) {
    match effect {
        AdapterEffect::None => {}
        AdapterEffect::ClearComposition => context.clear_composition(),
        AdapterEffect::UpdateComposition {
            text,
            candidates,
            page,
            page_count,
            highlighted,
        } => context.update_composition(text, candidates, *page, *page_count, *highlighted),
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
mod tests;
