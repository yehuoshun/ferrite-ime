#![cfg(all(windows, feature = "com"))]

use windows::Win32::UI::TextServices::ITfContext;

use ferrite_tsf_host::{HostError, HostRuntime};

use crate::{ComTsfBridge, WindowsSinkError};

/// Lifecycle owned by the Windows TSF text-service façade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsTsfServiceState {
    Created,
    Active,
    Focused,
    Suspended,
    Deactivated,
}

/// Windows-specific lifecycle façade around the COM key sink and TSF context.
///
/// This type owns the safe host state and the edit-session context bound to
/// the focused `ITfContext`. A TSF registration layer can use the contained
/// `ComTsfBridge` as its `ITfKeyEventSink` implementation; class registration
/// and profile registration remain separate concerns.
pub struct WindowsTsfTextService {
    bridge: ComTsfBridge,
    state: WindowsTsfServiceState,
    thread_id: u32,
}

impl WindowsTsfTextService {
    pub fn new(candidate_limit: usize) -> Self {
        Self {
            bridge: ComTsfBridge::new(candidate_limit),
            state: WindowsTsfServiceState::Created,
            thread_id: 0,
        }
    }

    /// 使用运行时配置与学习数据构建文本服务。
    pub fn with_runtime(runtime: &HostRuntime) -> Self {
        Self {
            bridge: ComTsfBridge::with_runtime(runtime),
            state: WindowsTsfServiceState::Created,
            thread_id: 0,
        }
    }

    pub fn state(&self) -> WindowsTsfServiceState {
        self.state
    }

    pub fn thread_id(&self) -> u32 {
        self.thread_id
    }

    pub fn bridge(&self) -> &ComTsfBridge {
        &self.bridge
    }

    pub fn bridge_mut(&mut self) -> &mut ComTsfBridge {
        &mut self.bridge
    }

    /// Move the platform-neutral host into its registered state and remember
    /// the TSF thread id used by `ITfContext::RequestEditSession`.
    pub fn activate(&mut self, thread_id: u32) -> Result<(), WindowsSinkError> {
        match self.state {
            WindowsTsfServiceState::Created | WindowsTsfServiceState::Suspended => {
                self.bridge.key_sink_mut().activate()?;
                self.bridge.set_thread_id(thread_id);
                self.thread_id = thread_id;
                self.state = WindowsTsfServiceState::Active;
                Ok(())
            }
            WindowsTsfServiceState::Active | WindowsTsfServiceState::Focused => {
                Err(WindowsSinkError::Host(HostError::AlreadyRegistered))
            }
            WindowsTsfServiceState::Deactivated => {
                Err(WindowsSinkError::Host(HostError::AlreadyShutdown))
            }
        }
    }

    /// Attach a focused TSF context and enable key consumption.
    pub fn focus_context(&mut self, context: ITfContext) -> Result<(), WindowsSinkError> {
        match self.state {
            WindowsTsfServiceState::Active => {
                self.bridge.key_sink_mut().focus()?;
                self.bridge.attach_context(context);
                self.state = WindowsTsfServiceState::Focused;
                Ok(())
            }
            WindowsTsfServiceState::Focused => {
                self.bridge.attach_context(context);
                Ok(())
            }
            WindowsTsfServiceState::Suspended => {
                self.bridge.key_sink_mut().activate()?;
                self.bridge.key_sink_mut().focus()?;
                self.bridge.attach_context(context);
                self.state = WindowsTsfServiceState::Focused;
                Ok(())
            }
            WindowsTsfServiceState::Created => {
                Err(WindowsSinkError::Host(HostError::NotRegistered))
            }
            WindowsTsfServiceState::Deactivated => {
                Err(WindowsSinkError::Host(HostError::AlreadyShutdown))
            }
        }
    }

    /// Suspend key handling and release the focused TSF context.
    pub fn clear_focus(&mut self) -> Result<(), WindowsSinkError> {
        match self.state {
            WindowsTsfServiceState::Focused => {
                self.bridge.key_sink_mut().suspend()?;
                self.bridge.detach_context();
                self.state = WindowsTsfServiceState::Suspended;
                Ok(())
            }
            WindowsTsfServiceState::Active | WindowsTsfServiceState::Suspended => {
                self.bridge.detach_context();
                Ok(())
            }
            WindowsTsfServiceState::Created => {
                Err(WindowsSinkError::Host(HostError::NotRegistered))
            }
            WindowsTsfServiceState::Deactivated => {
                Err(WindowsSinkError::Host(HostError::AlreadyShutdown))
            }
        }
    }

    /// Shut down the host and release any context reference.
    pub fn deactivate(&mut self) -> Result<(), WindowsSinkError> {
        match self.state {
            WindowsTsfServiceState::Deactivated => {
                Err(WindowsSinkError::Host(HostError::AlreadyShutdown))
            }
            _ => {
                self.bridge.key_sink_mut().deactivate()?;
                self.bridge.detach_context();
                self.state = WindowsTsfServiceState::Deactivated;
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{WindowsTsfServiceState, WindowsTsfTextService};
    use crate::WindowsSinkError;
    use ferrite_tsf_host::HostError;

    #[test]
    fn lifecycle_transitions_record_thread_id_and_reject_reentry() {
        let mut service = WindowsTsfTextService::new(5);
        assert_eq!(service.state(), WindowsTsfServiceState::Created);
        assert_eq!(
            service.clear_focus(),
            Err(WindowsSinkError::Host(HostError::NotRegistered))
        );

        service.activate(7).expect("service activates");
        assert_eq!(service.state(), WindowsTsfServiceState::Active);
        assert_eq!(service.thread_id(), 7);
        assert_eq!(
            service.activate(7),
            Err(WindowsSinkError::Host(HostError::AlreadyRegistered))
        );

        service
            .clear_focus()
            .expect("active service can clear focus");
        assert_eq!(service.state(), WindowsTsfServiceState::Active);

        service.deactivate().expect("service deactivates");
        assert_eq!(service.state(), WindowsTsfServiceState::Deactivated);
        assert_eq!(
            service.deactivate(),
            Err(WindowsSinkError::Host(HostError::AlreadyShutdown))
        );
    }
}
