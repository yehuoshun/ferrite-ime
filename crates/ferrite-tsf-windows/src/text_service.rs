#![cfg(all(windows, target_env = "msvc", feature = "com"))]

use windows::Win32::UI::TextServices::ITfContext;

use ferrite_tsf_host::HostError;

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
/// This type owns the safe host state and the current `ITfContext` reference. A
/// TSF registration layer can use the contained `ComTsfBridge` as its
/// `ITfKeyEventSink` implementation; class registration, profile registration,
/// and edit-session text-store operations remain separate concerns.
pub struct WindowsTsfTextService<C: ferrite_tsf_host::TextServiceContext> {
    bridge: ComTsfBridge<C>,
    state: WindowsTsfServiceState,
}

impl<C: ferrite_tsf_host::TextServiceContext> WindowsTsfTextService<C> {
    pub fn new(context: C, candidate_limit: usize) -> Self {
        Self {
            bridge: ComTsfBridge::new(crate::WindowsKeySink::new(context, candidate_limit)),
            state: WindowsTsfServiceState::Created,
        }
    }

    pub fn state(&self) -> WindowsTsfServiceState {
        self.state
    }

    pub fn bridge(&self) -> &ComTsfBridge<C> {
        &self.bridge
    }

    pub fn bridge_mut(&mut self) -> &mut ComTsfBridge<C> {
        &mut self.bridge
    }

    /// Move the platform-neutral host into its registered state.
    pub fn activate(&mut self) -> Result<(), WindowsSinkError> {
        match self.state {
            WindowsTsfServiceState::Created => {
                self.bridge.key_sink_mut().activate()?;
                self.state = WindowsTsfServiceState::Active;
                Ok(())
            }
            WindowsTsfServiceState::Active | WindowsTsfServiceState::Focused => {
                Err(WindowsSinkError::Host(HostError::AlreadyRegistered))
            }
            WindowsTsfServiceState::Suspended => {
                self.bridge.key_sink_mut().activate()?;
                self.state = WindowsTsfServiceState::Active;
                Ok(())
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
            WindowsTsfServiceState::Active => {
                self.bridge.detach_context();
                Ok(())
            }
            WindowsTsfServiceState::Suspended => {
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
