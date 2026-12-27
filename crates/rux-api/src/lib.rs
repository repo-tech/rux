use rux_distro::DistroCatalogEntry;
use serde::{Deserialize, Serialize};

pub const RUX_API_MAJOR: u32 = 1;
pub const RUX_API_MINOR: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiVersion {
    pub major: u32,
    pub minor: u32,
}

impl ApiVersion {
    pub fn current() -> Self {
        Self {
            major: RUX_API_MAJOR,
            minor: RUX_API_MINOR,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealthStatus {
    Healthy,
    Degraded,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHealth {
    pub api: ApiVersion,
    pub status: HealthStatus,
    pub linux_boot_supported: bool,
    pub wsl_dependency: bool,
    pub docker_dependency: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistributionList {
    pub api: ApiVersion,
    pub distributions: Vec<DistroCatalogEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockerStatus {
    NotInstalled,
    InstalledStopped,
    Running,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockerCapability {
    pub status: DockerStatus,
    pub guest_api_detected: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuxApiErrorKind {
    NotImplemented,
    UnsupportedHost,
    DistributionNotFound,
    GuestUnavailable,
    PrivilegeRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuxApiError {
    pub kind: RuxApiErrorKind,
    pub message: String,
}

pub fn runtime_health(status: HealthStatus) -> RuntimeHealth {
    RuntimeHealth {
        api: ApiVersion::current(),
        status,
        linux_boot_supported: false,
        wsl_dependency: false,
        docker_dependency: false,
    }
}
