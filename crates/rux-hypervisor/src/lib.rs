mod guest_state;
pub use guest_state::{
    control_pipe_path, now_epoch_seconds, GuestControlRequest, GuestControlResponse, GuestRecord,
    GuestRegistry, ShutdownMode,
};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use thiserror::Error;

pub const DEFAULT_GUEST_CPUS: u32 = 1;
pub const DEFAULT_GUEST_MEMORY_MB: u32 = 512;
pub const MIN_GUEST_MEMORY_MB: u32 = 256;
pub const MAX_GUEST_MEMORY_MB: u32 = 2048;
pub const DEFAULT_STARTUP_TIMEOUT_SECONDS: u64 = 120;
pub const DEFAULT_SHUTDOWN_TIMEOUT_SECONDS: u64 = 15;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmConfig {
    pub name: String,
    pub cpus: u32,
    pub memory_mb: u32,
    #[serde(default)]
    pub boot_disk_path: Option<PathBuf>,
    /// Optional preformatted ext4 data `.vhdx` attached to Linux direct boot.
    #[serde(default)]
    pub data_disk_path: Option<PathBuf>,
    #[serde(default)]
    pub kernel_path: Option<PathBuf>,
    #[serde(default)]
    pub initrd_path: Option<PathBuf>,
    #[serde(default)]
    pub kernel_cmdline: Option<String>,
    #[serde(default)]
    pub console_pipe_path: Option<PathBuf>,
}

impl VmConfig {
    pub fn validate(&self) -> Result<(), LifecycleError> {
        if self.name.trim().is_empty() || self.name.len() > 64 {
            return Err(LifecycleError::InvalidConfiguration(
                "VM name must contain 1 to 64 characters".to_string(),
            ));
        }
        if !self.name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        }) {
            return Err(LifecycleError::InvalidConfiguration(
                "VM name may contain only ASCII letters, digits, '-', '_', and '.'".to_string(),
            ));
        }
        if !(1..=64).contains(&self.cpus) {
            return Err(LifecycleError::InvalidConfiguration(
                "VM CPU count must be between 1 and 64".to_string(),
            ));
        }
        if !(MIN_GUEST_MEMORY_MB..=MAX_GUEST_MEMORY_MB).contains(&self.memory_mb) {
            return Err(LifecycleError::InvalidConfiguration(format!(
                "VM memory must be between {MIN_GUEST_MEMORY_MB} and {MAX_GUEST_MEMORY_MB} MB"
            )));
        }
        let direct_boot_fields = [
            self.kernel_path.is_some(),
            self.initrd_path.is_some(),
            self.console_pipe_path.is_some(),
        ];
        if direct_boot_fields.iter().any(|field| *field)
            && !direct_boot_fields.iter().all(|field| *field)
        {
            return Err(LifecycleError::InvalidConfiguration(
                "Linux direct boot requires kernel_path, initrd_path, and console_pipe_path"
                    .to_string(),
            ));
        }
        if self.kernel_cmdline.is_some() && self.kernel_path.is_none() {
            return Err(LifecycleError::InvalidConfiguration(
                "kernel_cmdline is only valid for Linux direct boot".to_string(),
            ));
        }
        if self
            .kernel_cmdline
            .as_ref()
            .is_some_and(|cmdline| cmdline.len() > 4096 || cmdline.contains('\0'))
        {
            return Err(LifecycleError::InvalidConfiguration(
                "kernel command line must be at most 4096 bytes and contain no NUL".to_string(),
            ));
        }
        if self.kernel_path.is_some() && self.boot_disk_path.is_some() {
            return Err(LifecycleError::InvalidConfiguration(
                "select either Linux direct boot or a VHDX boot disk, not both".to_string(),
            ));
        }
        if let Some(data_disk) = &self.data_disk_path {
            if !data_disk
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("vhdx"))
            {
                return Err(LifecycleError::InvalidConfiguration(
                    "persistent data disk must use the .vhdx format".to_string(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VmState {
    Created,
    Starting,
    Running,
    Stopping,
    Stopped,
    Failed,
    Deleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackendKind {
    WindowsHypervisorPlatform,
    HostComputeSystem,
    Mock,
}

impl std::fmt::Display for BackendKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WindowsHypervisorPlatform => formatter.write_str("windows-whp"),
            Self::HostComputeSystem => formatter.write_str("windows-hcs"),
            Self::Mock => formatter.write_str("mock"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendCapabilities {
    pub kind: BackendKind,
    pub available: bool,
    pub host_version_supported: bool,
    pub virtualization_enabled: Option<bool>,
    pub elevated_verification_required: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum LifecycleError {
    #[error("backend is not initialized")]
    NotInitialized,
    #[error("VM configuration is invalid: {0}")]
    InvalidConfiguration(String),
    #[error("VM '{0}' already exists")]
    AlreadyExists(String),
    #[error("VM '{0}' was not found")]
    NotFound(String),
    #[error("invalid lifecycle transition for VM '{vm}' from {from:?} to {to:?}")]
    InvalidTransition {
        vm: String,
        from: VmState,
        to: VmState,
    },
    #[error("required host capability is unavailable: {0}")]
    UnsupportedHost(String),
    #[error("insufficient Windows privileges: {0}")]
    PrivilegeRequired(String),
    #[error("backend initialization failed: {0}")]
    Initialization(String),
    #[error("feature is not implemented: {0}")]
    NotImplemented(String),
    #[error("VM operation failed: {0}")]
    Operation(String),
    #[error("resource cleanup failed: {0}")]
    Cleanup(String),
}

pub trait HypervisorBackend: Send + Sync {
    fn kind(&self) -> BackendKind;
    fn capabilities(&self) -> BackendCapabilities;
    fn initialize(&mut self) -> Result<(), LifecycleError>;
    fn create_vm(&mut self, config: VmConfig) -> Result<VmState, LifecycleError>;
    fn start_vm(&mut self, name: &str) -> Result<VmState, LifecycleError>;
    fn stop_vm(&mut self, name: &str) -> Result<VmState, LifecycleError>;
    fn status(&self, name: &str) -> Result<VmState, LifecycleError>;
    fn delete_vm(&mut self, name: &str) -> Result<(), LifecycleError>;
}

pub struct MockBackend {
    initialized: bool,
    vms: BTreeMap<String, VmState>,
    fail_initialization: bool,
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MockBackend {
    pub fn new() -> Self {
        Self {
            initialized: false,
            vms: BTreeMap::new(),
            fail_initialization: false,
        }
    }

    pub fn with_initialization_failure(mut self) -> Self {
        self.fail_initialization = true;
        self
    }
}

impl HypervisorBackend for MockBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Mock
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            kind: BackendKind::Mock,
            available: true,
            host_version_supported: true,
            virtualization_enabled: None,
            elevated_verification_required: false,
            detail: "deterministic portable test backend".to_string(),
        }
    }

    fn initialize(&mut self) -> Result<(), LifecycleError> {
        if self.fail_initialization {
            return Err(LifecycleError::Initialization(
                "configured mock initialization failure".to_string(),
            ));
        }
        self.initialized = true;
        Ok(())
    }

    fn create_vm(&mut self, config: VmConfig) -> Result<VmState, LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        config.validate()?;
        if self.vms.contains_key(&config.name) {
            return Err(LifecycleError::AlreadyExists(config.name));
        }
        self.vms.insert(config.name, VmState::Stopped);
        Ok(VmState::Stopped)
    }

    fn start_vm(&mut self, name: &str) -> Result<VmState, LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        let state = self
            .vms
            .get_mut(name)
            .ok_or_else(|| LifecycleError::NotFound(name.to_string()))?;
        if *state != VmState::Stopped {
            return Err(LifecycleError::InvalidTransition {
                vm: name.to_string(),
                from: *state,
                to: VmState::Running,
            });
        }
        *state = VmState::Running;
        Ok(VmState::Running)
    }

    fn stop_vm(&mut self, name: &str) -> Result<VmState, LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        let state = self
            .vms
            .get_mut(name)
            .ok_or_else(|| LifecycleError::NotFound(name.to_string()))?;
        if *state != VmState::Running {
            return Err(LifecycleError::InvalidTransition {
                vm: name.to_string(),
                from: *state,
                to: VmState::Stopped,
            });
        }
        *state = VmState::Stopped;
        Ok(VmState::Stopped)
    }

    fn status(&self, name: &str) -> Result<VmState, LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        self.vms
            .get(name)
            .copied()
            .ok_or_else(|| LifecycleError::NotFound(name.to_string()))
    }

    fn delete_vm(&mut self, name: &str) -> Result<(), LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        let state = self
            .vms
            .get(name)
            .ok_or_else(|| LifecycleError::NotFound(name.to_string()))?;
        if *state == VmState::Running {
            return Err(LifecycleError::InvalidTransition {
                vm: name.to_string(),
                from: *state,
                to: VmState::Deleted,
            });
        }
        self.vms.remove(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_config() -> VmConfig {
        VmConfig {
            name: "test-vm".to_string(),
            cpus: 2,
            memory_mb: 2048,
            boot_disk_path: None,
            data_disk_path: None,
            kernel_path: None,
            initrd_path: None,
            kernel_cmdline: None,
            console_pipe_path: None,
        }
    }

    #[test]
    fn create_start_stop_delete() {
        let mut backend = MockBackend::new();
        backend.initialize().unwrap();
        assert_eq!(backend.create_vm(valid_config()).unwrap(), VmState::Stopped);
        assert_eq!(backend.start_vm("test-vm").unwrap(), VmState::Running);
        assert_eq!(backend.status("test-vm").unwrap(), VmState::Running);
        assert_eq!(backend.stop_vm("test-vm").unwrap(), VmState::Stopped);
        backend.delete_vm("test-vm").unwrap();
    }

    #[test]
    fn rejects_duplicate_and_invalid_config() {
        let mut backend = MockBackend::new();
        backend.initialize().unwrap();
        backend.create_vm(valid_config()).unwrap();
        assert!(matches!(
            backend.create_vm(valid_config()),
            Err(LifecycleError::AlreadyExists(_))
        ));
        let mut invalid = valid_config();
        invalid.memory_mb = MIN_GUEST_MEMORY_MB - 1;
        assert!(matches!(
            backend.create_vm(invalid),
            Err(LifecycleError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn enforces_resource_limits() {
        let mut config = valid_config();
        config.cpus = 65;
        assert!(matches!(
            config.validate(),
            Err(LifecycleError::InvalidConfiguration(_))
        ));
        config.cpus = 2;
        config.memory_mb = MAX_GUEST_MEMORY_MB + 1;
        assert!(matches!(
            config.validate(),
            Err(LifecycleError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn rejects_invalid_transitions() {
        let mut backend = MockBackend::new();
        backend.initialize().unwrap();
        backend.create_vm(valid_config()).unwrap();
        assert!(matches!(
            backend.stop_vm("test-vm"),
            Err(LifecycleError::InvalidTransition { .. })
        ));
        backend.start_vm("test-vm").unwrap();
        assert!(matches!(
            backend.start_vm("test-vm"),
            Err(LifecycleError::InvalidTransition { .. })
        ));
        assert!(matches!(
            backend.delete_vm("test-vm"),
            Err(LifecycleError::InvalidTransition { .. })
        ));
    }

    #[test]
    fn initialization_failure_and_missing_vm() {
        let mut backend = MockBackend::new().with_initialization_failure();
        assert!(matches!(
            backend.initialize(),
            Err(LifecycleError::Initialization(_))
        ));
        let mut backend = MockBackend::new();
        backend.initialize().unwrap();
        assert!(matches!(
            backend.status("missing"),
            Err(LifecycleError::NotFound(_))
        ));
    }
}
