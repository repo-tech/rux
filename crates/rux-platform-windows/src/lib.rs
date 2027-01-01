use rux_core::{BackendKind, Platform, PlatformCapabilities, RuxError, RuxErrorKind};
use rux_hypervisor::{
    BackendCapabilities as HypervisorCapabilities, BackendKind as HypervisorKind,
    HypervisorBackend, LifecycleError, VmConfig, VmState, DEFAULT_SHUTDOWN_TIMEOUT_SECONDS,
    DEFAULT_STARTUP_TIMEOUT_SECONDS,
};
use std::time::Duration;
mod console;
mod explorer;
pub use console::{GuestCommandOutput, HcsSerialConsole, HcsSerialListener};
pub use explorer::{
    explorer_menu_status, install_explorer_menu, uninstall_explorer_menu, ExplorerError,
    ExplorerStatus,
};
#[cfg(any(target_os = "windows", test))]
mod hcs_vm;

pub struct WindowsPlatform;

pub struct WindowsHypervisorPlatformBackend {
    initialized: bool,
    partition: Option<usize>,
    config: Option<VmConfig>,
    state: VmState,
}

pub struct HostComputeSystemBackend {
    initialized: bool,
    #[cfg(target_os = "windows")]
    hcs: Option<hcs_vm::HcsVmBackend>,
}

impl Default for HostComputeSystemBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl HostComputeSystemBackend {
    pub fn new() -> Self {
        Self {
            initialized: false,
            #[cfg(target_os = "windows")]
            hcs: None,
        }
    }

    /// Returns the serial console named-pipe path for a guest, if known.
    ///
    /// The HCS backend currently tracks guests in this process only.
    pub fn console_pipe_path(
        &self,
        name: &str,
    ) -> Result<Option<std::path::PathBuf>, LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        #[cfg(target_os = "windows")]
        {
            self.hcs
                .as_ref()
                .ok_or(LifecycleError::NotInitialized)?
                .console_pipe_path(name)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = name;
            Err(LifecycleError::UnsupportedHost(
                "Host Compute System requires Windows".into(),
            ))
        }
    }

    pub fn create_vm_with_timeout(
        &mut self,
        config: VmConfig,
        timeout: Duration,
    ) -> Result<VmState, LifecycleError> {
        let timeout_ms = timeout_to_ms(timeout)?;
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        #[cfg(target_os = "windows")]
        {
            self.hcs
                .as_mut()
                .ok_or(LifecycleError::NotInitialized)?
                .create(config, timeout_ms)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (config, timeout_ms);
            Err(LifecycleError::UnsupportedHost(
                "Host Compute System requires Windows".into(),
            ))
        }
    }

    pub fn start_vm_with_timeout(
        &mut self,
        name: &str,
        timeout: Duration,
    ) -> Result<VmState, LifecycleError> {
        let timeout_ms = timeout_to_ms(timeout)?;
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        #[cfg(target_os = "windows")]
        {
            self.hcs
                .as_mut()
                .ok_or(LifecycleError::NotInitialized)?
                .start(name, timeout_ms)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (name, timeout_ms);
            Err(LifecycleError::UnsupportedHost(
                "Host Compute System requires Windows".into(),
            ))
        }
    }

    pub fn stop_vm_with_timeout(
        &mut self,
        name: &str,
        timeout: Duration,
    ) -> Result<VmState, LifecycleError> {
        let timeout_ms = timeout_to_ms(timeout)?;
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        #[cfg(target_os = "windows")]
        {
            self.hcs
                .as_mut()
                .ok_or(LifecycleError::NotInitialized)?
                .stop(name, timeout_ms)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (name, timeout_ms);
            Err(LifecycleError::UnsupportedHost(
                "Host Compute System requires Windows".into(),
            ))
        }
    }
}

fn timeout_to_ms(timeout: Duration) -> Result<u32, LifecycleError> {
    u32::try_from(timeout.as_millis())
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            LifecycleError::InvalidConfiguration(
                "HCS operation timeout must be between 1 ms and 49 days".into(),
            )
        })
}

impl Default for WindowsHypervisorPlatformBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsHypervisorPlatformBackend {
    pub fn new() -> Self {
        Self {
            initialized: false,
            partition: None,
            config: None,
            state: VmState::Deleted,
        }
    }
}

impl Platform for WindowsPlatform {
    fn capabilities(&self) -> Result<PlatformCapabilities, RuxError> {
        if !cfg!(target_os = "windows") {
            return Err(RuxError::new(
                RuxErrorKind::UnsupportedPlatform,
                "the Windows platform detector can only run on Windows",
            ));
        }

        let architecture =
            std::env::var("PROCESSOR_ARCHITECTURE").unwrap_or_else(|_| "unknown".to_string());
        let os_build = std::env::var("RUX_TEST_OS_BUILD")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(read_windows_build);
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let system32 = std::path::Path::new(&system_root).join("System32");
        let whp_api_present = system32.join("WinHvPlatform.dll").is_file();
        let hcs_api_present = system32.join("computecore.dll").is_file();
        let virtualization_dll_present = whp_api_present || hcs_api_present;

        Ok(PlatformCapabilities {
            os_name: "Microsoft Windows".to_string(),
            os_build,
            architecture,
            hypervisor_detected: None,
            virtualization_dll_present,
            backend: if os_build >= 18362 && whp_api_present {
                BackendKind::WindowsHypervisorPlatform
            } else {
                BackendKind::Unavailable
            },
        })
    }
}

impl HypervisorBackend for WindowsHypervisorPlatformBackend {
    fn kind(&self) -> HypervisorKind {
        HypervisorKind::WindowsHypervisorPlatform
    }

    fn capabilities(&self) -> HypervisorCapabilities {
        #[cfg(target_os = "windows")]
        {
            let system_root =
                std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
            let dll_present = std::path::Path::new(&system_root)
                .join("System32")
                .join("WinHvPlatform.dll")
                .is_file();
            HypervisorCapabilities {
                kind: HypervisorKind::WindowsHypervisorPlatform,
                available: dll_present,
                host_version_supported: read_windows_build() >= 18362,
                virtualization_enabled: None,
                elevated_verification_required: true,
                detail: if dll_present {
                    "WinHvPlatform.dll found; firmware and feature state are unknown, and actual partition creation is unverified"
                        .to_string()
                } else {
                    "WinHvPlatform.dll is unavailable".to_string()
                },
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            HypervisorCapabilities {
                kind: HypervisorKind::WindowsHypervisorPlatform,
                available: false,
                host_version_supported: false,
                virtualization_enabled: None,
                elevated_verification_required: false,
                detail: "Windows Hypervisor Platform is unavailable on this host".to_string(),
            }
        }
    }

    fn initialize(&mut self) -> Result<(), LifecycleError> {
        #[cfg(not(target_os = "windows"))]
        {
            Err(LifecycleError::UnsupportedHost(
                "Windows Hypervisor Platform requires Windows".to_string(),
            ))
        }
        #[cfg(target_os = "windows")]
        {
            let capabilities = self.capabilities();
            if !capabilities.host_version_supported {
                return Err(LifecycleError::UnsupportedHost(
                    "Windows build 18362 or newer is required".to_string(),
                ));
            }
            if !capabilities.available {
                return Err(LifecycleError::UnsupportedHost(
                    "WinHvPlatform.dll is unavailable; enable Windows Hypervisor Platform"
                        .to_string(),
                ));
            }
            self.initialized = true;
            Ok(())
        }
    }

    fn create_vm(&mut self, config: VmConfig) -> Result<VmState, LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        config.validate()?;
        if self.partition.is_some() {
            return Err(LifecycleError::AlreadyExists(config.name));
        }

        #[cfg(not(target_os = "windows"))]
        {
            Err(LifecycleError::UnsupportedHost(
                "Windows Hypervisor Platform requires Windows".to_string(),
            ))
        }
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::Foundation::FreeLibrary;
            use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

            let mut dll_name = "WinHvPlatform.dll"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>();
            let library = unsafe { LoadLibraryW(dll_name.as_mut_ptr()) };
            if library.is_null() {
                return Err(LifecycleError::UnsupportedHost(
                    "could not load WinHvPlatform.dll".to_string(),
                ));
            }

            let create_name = std::ffi::CString::new("WHvCreatePartition")
                .map_err(|_| LifecycleError::Operation("invalid API symbol".to_string()))?;
            let setup_name = std::ffi::CString::new("WHvSetupPartition")
                .map_err(|_| LifecycleError::Operation("invalid API symbol".to_string()))?;
            let delete_name = std::ffi::CString::new("WHvDeletePartition")
                .map_err(|_| LifecycleError::Operation("invalid API symbol".to_string()))?;

            type CreatePartition = unsafe extern "system" fn(*mut usize) -> i32;
            type SetupPartition = unsafe extern "system" fn(usize) -> i32;
            type DeletePartition = unsafe extern "system" fn(usize) -> i32;

            let create_address = match unsafe { get_proc_address(library, create_name.as_ptr()) } {
                Some(address) => address,
                None => {
                    unsafe { FreeLibrary(library) };
                    return Err(LifecycleError::UnsupportedHost(
                        "WHvCreatePartition is unavailable".to_string(),
                    ));
                }
            };
            let setup_address = match unsafe { get_proc_address(library, setup_name.as_ptr()) } {
                Some(address) => address,
                None => {
                    unsafe { FreeLibrary(library) };
                    return Err(LifecycleError::UnsupportedHost(
                        "WHvSetupPartition is unavailable".to_string(),
                    ));
                }
            };
            let delete_address = match unsafe { get_proc_address(library, delete_name.as_ptr()) } {
                Some(address) => address,
                None => {
                    unsafe { FreeLibrary(library) };
                    return Err(LifecycleError::UnsupportedHost(
                        "WHvDeletePartition is unavailable".to_string(),
                    ));
                }
            };

            let create: CreatePartition = unsafe { std::mem::transmute(create_address) };
            let setup: SetupPartition = unsafe { std::mem::transmute(setup_address) };
            let delete_partition: DeletePartition = unsafe { std::mem::transmute(delete_address) };

            let mut partition = 0usize;
            let create_result = unsafe { create(&mut partition) };
            if create_result != 0 {
                unsafe { FreeLibrary(library) };
                return Err(LifecycleError::PrivilegeRequired(format!(
                    "WHvCreatePartition failed with HRESULT 0x{:08X}; enable WHP and run with required privileges",
                    create_result as u32
                )));
            }

            let setup_result = unsafe { setup(partition) };
            if setup_result != 0 {
                let _ = unsafe { delete_partition(partition) };
                unsafe { FreeLibrary(library) };
                return Err(LifecycleError::Operation(format!(
                    "WHvSetupPartition failed with HRESULT 0x{:08X}",
                    setup_result as u32
                )));
            }

            self.partition = Some(partition);
            self.config = Some(config);
            self.state = VmState::Created;
            unsafe { FreeLibrary(library) };
            Ok(VmState::Created)
        }
    }

    fn start_vm(&mut self, name: &str) -> Result<VmState, LifecycleError> {
        let Some(config) = &self.config else {
            return Err(LifecycleError::NotFound(name.to_string()));
        };
        if config.name != name {
            return Err(LifecycleError::NotFound(name.to_string()));
        }
        Err(LifecycleError::NotImplemented(
            "WHP virtual processor setup and kernel boot are not implemented".to_string(),
        ))
    }

    fn stop_vm(&mut self, name: &str) -> Result<VmState, LifecycleError> {
        let Some(config) = &self.config else {
            return Err(LifecycleError::NotFound(name.to_string()));
        };
        if config.name != name {
            return Err(LifecycleError::NotFound(name.to_string()));
        }
        Err(LifecycleError::NotImplemented(
            "WHP running-VM shutdown is not implemented".to_string(),
        ))
    }

    fn status(&self, name: &str) -> Result<VmState, LifecycleError> {
        let Some(config) = &self.config else {
            return Err(LifecycleError::NotFound(name.to_string()));
        };
        if config.name != name {
            return Err(LifecycleError::NotFound(name.to_string()));
        }
        if self.partition.is_none() {
            Ok(VmState::Deleted)
        } else {
            Ok(self.state)
        }
    }

    fn delete_vm(&mut self, name: &str) -> Result<(), LifecycleError> {
        let Some(config) = &self.config else {
            return Err(LifecycleError::NotFound(name.to_string()));
        };
        if config.name != name {
            return Err(LifecycleError::NotFound(name.to_string()));
        }
        if self.state == VmState::Running {
            return Err(LifecycleError::InvalidTransition {
                vm: name.to_string(),
                from: VmState::Running,
                to: VmState::Deleted,
            });
        }

        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::Foundation::FreeLibrary;
            use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
            let mut dll_name = "WinHvPlatform.dll"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>();
            let library = unsafe { LoadLibraryW(dll_name.as_mut_ptr()) };
            if !library.is_null() {
                if let Ok(symbol) = std::ffi::CString::new("WHvDeletePartition") {
                    if let Some(address) = unsafe { get_proc_address(library, symbol.as_ptr()) } {
                        type DeletePartition = unsafe extern "system" fn(usize) -> i32;
                        let delete_partition: DeletePartition =
                            unsafe { std::mem::transmute(address) };
                        if let Some(partition) = self.partition {
                            let result = unsafe { delete_partition(partition) };
                            if result != 0 {
                                unsafe { FreeLibrary(library) };
                                return Err(LifecycleError::Cleanup(format!(
                                    "WHvDeletePartition failed with HRESULT 0x{:08X}",
                                    result as u32
                                )));
                            }
                        }
                    }
                }
                unsafe { FreeLibrary(library) };
            }
        }

        self.partition = None;
        self.config = None;
        self.state = VmState::Deleted;
        Ok(())
    }
}

impl HypervisorBackend for HostComputeSystemBackend {
    fn kind(&self) -> HypervisorKind {
        HypervisorKind::HostComputeSystem
    }

    fn capabilities(&self) -> HypervisorCapabilities {
        #[cfg(target_os = "windows")]
        {
            let system_root =
                std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
            let dll_present = std::path::Path::new(&system_root)
                .join("System32")
                .join("computecore.dll")
                .is_file();
            HypervisorCapabilities {
                kind: HypervisorKind::HostComputeSystem,
                available: dll_present,
                host_version_supported: read_windows_build() >= 17763,
                virtualization_enabled: None,
                elevated_verification_required: true,
                detail: if dll_present {
                    "computecore.dll found; HCS exports can load, but VM creation capability is unverified"
                        .to_string()
                } else {
                    "computecore.dll is unavailable".to_string()
                },
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            HypervisorCapabilities {
                kind: HypervisorKind::HostComputeSystem,
                available: false,
                host_version_supported: false,
                virtualization_enabled: None,
                elevated_verification_required: false,
                detail: "Host Compute System is unavailable on this host".to_string(),
            }
        }
    }

    fn initialize(&mut self) -> Result<(), LifecycleError> {
        #[cfg(not(target_os = "windows"))]
        {
            Err(LifecycleError::UnsupportedHost(
                "Host Compute System requires Windows".to_string(),
            ))
        }
        #[cfg(target_os = "windows")]
        {
            let capabilities = self.capabilities();
            if !capabilities.host_version_supported {
                return Err(LifecycleError::UnsupportedHost(
                    "Windows build 17763 or newer is required".to_string(),
                ));
            }
            if !capabilities.available {
                return Err(LifecycleError::UnsupportedHost(
                    "computecore.dll is unavailable".to_string(),
                ));
            }
            if self.initialized {
                return Ok(());
            }
            self.hcs = Some(hcs_vm::HcsVmBackend::load()?);
            self.initialized = true;
            Ok(())
        }
    }

    fn create_vm(&mut self, config: VmConfig) -> Result<VmState, LifecycleError> {
        self.create_vm_with_timeout(config, Duration::from_secs(DEFAULT_STARTUP_TIMEOUT_SECONDS))
    }

    fn start_vm(&mut self, name: &str) -> Result<VmState, LifecycleError> {
        self.start_vm_with_timeout(name, Duration::from_secs(DEFAULT_STARTUP_TIMEOUT_SECONDS))
    }

    fn stop_vm(&mut self, name: &str) -> Result<VmState, LifecycleError> {
        self.stop_vm_with_timeout(name, Duration::from_secs(DEFAULT_SHUTDOWN_TIMEOUT_SECONDS))
    }

    fn status(&self, name: &str) -> Result<VmState, LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        #[cfg(target_os = "windows")]
        {
            self.hcs
                .as_ref()
                .ok_or(LifecycleError::NotInitialized)?
                .status(name)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = name;
            Err(LifecycleError::UnsupportedHost(
                "Host Compute System requires Windows".into(),
            ))
        }
    }

    fn delete_vm(&mut self, name: &str) -> Result<(), LifecycleError> {
        if !self.initialized {
            return Err(LifecycleError::NotInitialized);
        }
        #[cfg(target_os = "windows")]
        {
            self.hcs
                .as_mut()
                .ok_or(LifecycleError::NotInitialized)?
                .delete(name)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = name;
            Err(LifecycleError::UnsupportedHost(
                "Host Compute System requires Windows".into(),
            ))
        }
    }
}

#[cfg(target_os = "windows")]
unsafe fn get_proc_address(
    library: *mut std::ffi::c_void,
    name: *const i8,
) -> Option<unsafe extern "system" fn() -> isize> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    GetProcAddress(library, name.cast())
}

fn read_windows_build() -> u32 {
    #[cfg(target_os = "windows")]
    {
        use std::ptr;
        use windows_sys::Win32::System::Registry::{
            RegOpenKeyExW, RegQueryValueExW, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
        };

        fn wide(value: &str) -> Vec<u16> {
            value.encode_utf16().chain(std::iter::once(0)).collect()
        }

        let subkey = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        let name = wide("CurrentBuildNumber");
        let mut key = ptr::null_mut();
        let open_result =
            unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut key) };
        if open_result != 0 {
            return 0;
        }
        let mut data = [0u16; 32];
        let mut size = (data.len() * std::mem::size_of::<u16>())
            .try_into()
            .unwrap_or(0);
        let mut kind = REG_SZ;
        let query_result = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                ptr::null_mut(),
                &mut kind,
                data.as_mut_ptr().cast(),
                &mut size,
            )
        };
        unsafe {
            windows_sys::Win32::System::Registry::RegCloseKey(key);
        }
        if query_result != 0 {
            return 0;
        }
        let length = data
            .iter()
            .position(|character| *character == 0)
            .unwrap_or(data.len());
        String::from_utf16_lossy(&data[..length])
            .parse::<u32>()
            .unwrap_or(0)
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_windows_is_rejected() {
        if cfg!(target_os = "windows") {
            return;
        }
        assert!(matches!(
            WindowsPlatform.capabilities(),
            Err(RuxError {
                kind: RuxErrorKind::UnsupportedPlatform,
                ..
            })
        ));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn client_dll_presence_does_not_claim_a_running_hypervisor() {
        let capabilities = WindowsPlatform.capabilities().unwrap();
        assert!(capabilities.virtualization_dll_present);
        assert_eq!(capabilities.hypervisor_detected, None);
    }

    #[test]
    fn whp_initialization_is_not_reported_as_running() {
        let mut backend = WindowsHypervisorPlatformBackend::new();
        let result = backend.initialize();
        if cfg!(target_os = "windows") {
            assert!(result.is_ok() || matches!(&result, Err(LifecycleError::UnsupportedHost(_))));
        } else {
            assert!(matches!(&result, Err(LifecycleError::UnsupportedHost(_))));
        }
        assert_ne!(backend.status("missing"), Ok(VmState::Running));
    }

    #[test]
    fn hcs_probe_never_reports_a_running_guest() {
        let mut backend = HostComputeSystemBackend::new();
        let result = backend.initialize();
        assert_eq!(backend.capabilities().virtualization_enabled, None);
        if cfg!(target_os = "windows") {
            assert!(
                result.is_ok()
                    || matches!(
                        &result,
                        Err(LifecycleError::UnsupportedHost(_))
                            | Err(LifecycleError::PrivilegeRequired(_))
                    )
            );
        } else {
            assert!(matches!(&result, Err(LifecycleError::UnsupportedHost(_))));
        }
    }

    #[test]
    fn hcs_lifecycle_never_claims_an_unmanaged_vm_succeeded() {
        let mut backend = HostComputeSystemBackend::new();
        assert!(matches!(
            backend.status("test-vm"),
            Err(LifecycleError::NotInitialized)
        ));
        assert!(matches!(
            backend.delete_vm("test-vm"),
            Err(LifecycleError::NotInitialized)
        ));
        #[cfg(target_os = "windows")]
        {
            backend
                .initialize()
                .expect("Windows CI must load the required HCS client exports");
            assert!(matches!(
                backend.status("test-vm"),
                Err(LifecycleError::NotFound(_))
            ));
            assert!(matches!(
                backend.start_vm("test-vm"),
                Err(LifecycleError::NotFound(_))
            ));
            assert!(matches!(
                backend.stop_vm("test-vm"),
                Err(LifecycleError::NotFound(_))
            ));
            assert!(matches!(
                backend.delete_vm("test-vm"),
                Err(LifecycleError::NotFound(_))
            ));
            assert!(matches!(
                backend.create_vm(VmConfig {
                    name: "test-vm".into(),
                    cpus: 1,
                    memory_mb: 512,
                    boot_disk_path: None,
                    data_disk_path: None,
                    kernel_path: None,
                    initrd_path: None,
                    kernel_cmdline: None,
                    console_pipe_path: None,
                }),
                Err(LifecycleError::InvalidConfiguration(_))
            ));
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "requires an elevated Windows Hypervisor Platform integration runner"]
    fn real_whp_partition_can_be_created_and_deleted() {
        let mut backend = WindowsHypervisorPlatformBackend::new();
        backend.initialize().unwrap();
        let config = VmConfig {
            name: "rux-phase2-test".to_string(),
            cpus: 1,
            memory_mb: 512,
            boot_disk_path: None,
            data_disk_path: None,
            kernel_path: None,
            initrd_path: None,
            kernel_cmdline: None,
            console_pipe_path: None,
        };
        let state = backend.create_vm(config).unwrap();
        assert_eq!(state, VmState::Created);
        assert_eq!(backend.status("rux-phase2-test").unwrap(), VmState::Created);
        backend.delete_vm("rux-phase2-test").unwrap();
    }
}
