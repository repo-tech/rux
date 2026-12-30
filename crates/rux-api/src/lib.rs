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

    /// Checks semantic compatibility: same major version and requested minor
    /// does not exceed the runtime's supported minor version.
    pub fn is_compatible_with(&self, requested: ApiVersion) -> bool {
        self.major == requested.major && requested.minor <= self.minor
    }
}

/// Supported host-to-guest transport kinds for the Rux/OxenDock bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BridgeTransport {
    WindowsNamedPipe,
    HcsSerialConsole,
    Hvsock,
}

/// Authenticated, versioned Docker Engine bridge descriptor exposed to
/// independent clients such as OxenDock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockerBridgeEndpoint {
    pub api: ApiVersion,
    pub transport: BridgeTransport,
    pub address: String,
    pub authenticated: bool,
    pub guest_name: String,
    pub docker: DockerCapability,
}

/// Versioned runtime integration contract returned by `rux api info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationContract {
    pub api: ApiVersion,
    pub health: RuntimeHealth,
    pub supported_transports: Vec<BridgeTransport>,
    pub docker_bridge: Option<DockerBridgeEndpoint>,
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
    runtime_health_with_boot_support(status, true)
}

pub fn runtime_health_with_boot_support(
    status: HealthStatus,
    linux_boot_supported: bool,
) -> RuntimeHealth {
    RuntimeHealth {
        api: ApiVersion::current(),
        status,
        linux_boot_supported,
        wsl_dependency: false,
        docker_dependency: false,
    }
}

pub fn integration_contract(status: HealthStatus) -> IntegrationContract {
    IntegrationContract {
        api: ApiVersion::current(),
        health: runtime_health(status),
        supported_transports: vec![
            BridgeTransport::WindowsNamedPipe,
            BridgeTransport::HcsSerialConsole,
        ],
        docker_bridge: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_version_negotiation_checks_major_and_minor() {
        let current = ApiVersion { major: 1, minor: 2 };
        assert!(current.is_compatible_with(ApiVersion { major: 1, minor: 0 }));
        assert!(current.is_compatible_with(ApiVersion { major: 1, minor: 2 }));
        assert!(!current.is_compatible_with(ApiVersion { major: 1, minor: 3 }));
        assert!(!current.is_compatible_with(ApiVersion { major: 2, minor: 0 }));
    }

    #[test]
    fn integration_contract_never_reports_wsl_or_docker_runtime_dependency() {
        let contract = integration_contract(HealthStatus::Degraded);
        assert_eq!(contract.api, ApiVersion::current());
        assert!(!contract.health.wsl_dependency);
        assert!(!contract.health.docker_dependency);
        assert!(contract.health.linux_boot_supported);
        assert!(contract.docker_bridge.is_none());
        assert!(serde_json::to_string(&contract).is_ok());
    }
}
