use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendKind {
    WindowsHypervisorPlatform,
    Mock,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub os_name: String,
    pub os_build: u32,
    pub architecture: String,
    pub hypervisor_detected: bool,
    pub virtualization_dll_present: bool,
    pub backend: BackendKind,
}

impl fmt::Display for PlatformCapabilities {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} build {} ({}), hypervisor={}, virtualization_dll={}, backend={:?}",
            self.os_name,
            self.os_build,
            self.architecture,
            self.hypervisor_detected,
            self.virtualization_dll_present,
            self.backend
        )
    }
}

pub trait Platform: Send + Sync {
    fn capabilities(&self) -> Result<PlatformCapabilities, RuxError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CapabilityStatus {
    Ready,
    RequiresElevation,
    Unsupported,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub name: String,
    pub status: CapabilityStatus,
    pub detail: String,
}

impl DoctorCheck {
    pub fn new(
        name: impl Into<String>,
        status: CapabilityStatus,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            status,
            detail: detail.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuxErrorKind {
    UnsupportedPlatform,
    MissingCapability,
    Configuration,
    NotImplemented,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{kind:?}: {message}")]
pub struct RuxError {
    pub kind: RuxErrorKind,
    pub message: String,
}

impl RuxError {
    pub fn new(kind: RuxErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}
