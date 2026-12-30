mod path_map;
pub use path_map::{
    linux_to_windows_path, windows_to_linux_path, MappedPath, PathMapError, WINDOWS_MOUNT_ROOT,
};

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
    pub hypervisor_detected: Option<bool>,
    pub virtualization_dll_present: bool,
    pub backend: BackendKind,
}

impl fmt::Display for PlatformCapabilities {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hypervisor = match self.hypervisor_detected {
            Some(true) => "detected",
            Some(false) => "not-detected",
            None => "unknown",
        };
        write!(
            f,
            "{} build {} ({}), hypervisor={}, virtualization_api_dll={}, backend_candidate={:?}",
            self.os_name,
            self.os_build,
            self.architecture,
            hypervisor,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_hypervisor_state_is_not_displayed_as_a_negative_result() {
        let capabilities = PlatformCapabilities {
            os_name: "Windows".to_string(),
            os_build: 19045,
            architecture: "AMD64".to_string(),
            hypervisor_detected: None,
            virtualization_dll_present: true,
            backend: BackendKind::WindowsHypervisorPlatform,
        };

        let display = capabilities.to_string();
        assert!(display.contains("hypervisor=unknown"));
        assert!(display.contains("virtualization_api_dll=true"));
        assert!(display.contains("backend_candidate=WindowsHypervisorPlatform"));
    }
}
