use rux_hypervisor::{LifecycleError, VmConfig};
use std::path::{Path, PathBuf};

const DEFAULT_LINUX_KERNEL_CMDLINE: &str =
    "8250_core.nr_uarts=1 8250_core.skip_txen_test=1 console=ttyS0,115200 rdinit=/init panic=-1";

fn linux_kernel_cmdline(config: &VmConfig) -> Result<String, LifecycleError> {
    let mut command_line = config
        .kernel_cmdline
        .as_deref()
        .unwrap_or(DEFAULT_LINUX_KERNEL_CMDLINE)
        .to_owned();
    if config.data_disk_path.is_some() {
        if command_line
            .split_ascii_whitespace()
            .any(|argument| argument.starts_with("rux.data_disk="))
        {
            return Err(LifecycleError::InvalidConfiguration(
                "kernel command line must not override the Rux data disk device".into(),
            ));
        }
        command_line.push_str(" rux.data_disk=/dev/sda");
    }
    if command_line.len() > 4096 {
        return Err(LifecycleError::InvalidConfiguration(
            "Linux kernel command line exceeds 4096 bytes after adding the data disk option".into(),
        ));
    }
    Ok(command_line)
}

pub(super) fn build_compute_system_configuration(
    config: &VmConfig,
) -> Result<String, LifecycleError> {
    config.validate()?;
    let (schema_minor, chipset, devices) = if let Some(kernel_path) = &config.kernel_path {
        let initrd_path = config.initrd_path.as_ref().ok_or_else(|| {
            LifecycleError::InvalidConfiguration("Linux direct boot requires an initrd".into())
        })?;
        let console_pipe_path = config.console_pipe_path.as_ref().ok_or_else(|| {
            LifecycleError::InvalidConfiguration(
                "Linux direct boot requires a named-pipe serial console".into(),
            )
        })?;
        let kernel_path = path_as_str(kernel_path, "HCS kernel path must be valid Unicode")?;
        let initrd_path = path_as_str(initrd_path, "HCS initrd path must be valid Unicode")?;
        let console_pipe_path = path_as_str(
            console_pipe_path,
            "HCS serial console path must be valid Unicode",
        )?;
        if !console_pipe_path.starts_with(r"\\.\pipe\") {
            return Err(LifecycleError::InvalidConfiguration(
                "HCS serial console must use a local named pipe".into(),
            ));
        }
        let kernel_cmdline = linux_kernel_cmdline(config)?;
        if !kernel_cmdline
            .split_ascii_whitespace()
            .any(|argument| argument == "console=ttyS0" || argument.starts_with("console=ttyS0,"))
        {
            return Err(LifecycleError::InvalidConfiguration(
                "Linux direct boot command line must enable console=ttyS0".into(),
            ));
        }
        let mut devices = serde_json::json!({
            "ComPorts": {
                "0": { "NamedPipe": console_pipe_path }
            }
        });
        if let Some(data_disk_path) = &config.data_disk_path {
            let data_disk_path = path_as_str(
                data_disk_path,
                "HCS persistent data disk path must be valid Unicode",
            )?;
            if !Path::new(data_disk_path)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("vhdx"))
            {
                return Err(LifecycleError::InvalidConfiguration(
                    "HCS persistent data disk must use the .vhdx format".into(),
                ));
            }
            devices["Scsi"] = serde_json::json!({
                "Data disk": {
                    "Attachments": {
                        "0": {
                            "Type": "VirtualDisk",
                            "Path": data_disk_path
                        }
                    }
                }
            });
        }
        (
            2,
            serde_json::json!({
                "LinuxKernelDirect": {
                    "KernelFilePath": kernel_path,
                    "InitRdPath": initrd_path,
                    "KernelCmdLine": kernel_cmdline
                }
            }),
            devices,
        )
    } else {
        let disk_path = config
            .boot_disk_path
            .as_ref()
            .ok_or_else(|| {
                LifecycleError::InvalidConfiguration(
                    "HCS Linux VMs require a bootable VHDX or Linux direct-boot kernel/initrd"
                        .into(),
                )
            })?
            .to_str()
            .ok_or_else(|| {
                LifecycleError::InvalidConfiguration(
                    "HCS boot disk path must be valid Unicode".into(),
                )
            })?;
        if !Path::new(disk_path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("vhdx"))
        {
            return Err(LifecycleError::InvalidConfiguration(
                "HCS boot disk must use the .vhdx format".into(),
            ));
        }
        (
            1,
            serde_json::json!({
                "Uefi": {
                    "BootThis": {
                        "DevicePath": "Primary disk",
                        "DiskNumber": 0,
                        "DeviceType": "ScsiDrive"
                    }
                }
            }),
            serde_json::json!({
                "Scsi": {
                    "Primary disk": {
                        "Attachments": {
                            "0": {
                                "Type": "VirtualDisk",
                                "Path": disk_path
                            }
                        }
                    }
                }
            }),
        )
    };
    let document = serde_json::json!({
        "SchemaVersion": { "Major": 2, "Minor": schema_minor },
        "Owner": "Rux",
        "ShouldTerminateOnLastHandleClosed": true,
        "VirtualMachine": {
            "Chipset": chipset,
            "ComputeTopology": {
                "Memory": {
                    "Backing": "Virtual",
                    "SizeInMB": config.memory_mb
                },
                "Processor": {
                    "Count": config.cpus
                }
            },
            "Devices": devices
        }
    });

    serde_json::to_string(&document)
        .map_err(|error| LifecycleError::InvalidConfiguration(error.to_string()))
}

fn path_as_str<'a>(path: &'a Path, error: &str) -> Result<&'a str, LifecycleError> {
    path.to_str()
        .ok_or_else(|| LifecycleError::InvalidConfiguration(error.into()))
}

fn hcs_error(action: &str, result: i32, details: &str) -> LifecycleError {
    let details = if details.is_empty() {
        String::new()
    } else {
        format!(": {details}")
    };
    let message = format!(
        "{action} failed with HRESULT 0x{:08X}{details}",
        result as u32
    );
    if matches!(result as u32, 0x8007_0005 | 0x8037_011B) {
        LifecycleError::PrivilegeRequired(format!(
            "{message}. Run from an elevated process or add the signed-in user to the \
             Hyper-V Administrators group, then sign out and back in."
        ))
    } else {
        LifecycleError::Operation(message)
    }
}

fn has_hresult(error: &LifecycleError, expected: u32) -> bool {
    error.to_string().contains(&format!("0x{expected:08X}"))
}

fn with_cleanup(error: LifecycleError, cleanup: Result<(), LifecycleError>) -> LifecycleError {
    match cleanup {
        Ok(()) => error,
        Err(cleanup) => LifecycleError::Cleanup(format!(
            "operation error: {error}; cleanup error: {cleanup}"
        )),
    }
}

#[cfg(target_os = "windows")]
pub(super) fn validate_boot_disk(path: &Path) -> Result<PathBuf, LifecycleError> {
    if !path.is_file() {
        return Err(LifecycleError::InvalidConfiguration(format!(
            "HCS boot disk does not exist or is not a file: {}",
            path.display()
        )));
    }
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("vhdx"))
    {
        return Err(LifecycleError::InvalidConfiguration(
            "HCS boot disk must use the .vhdx format".into(),
        ));
    }
    path.canonicalize().map_err(|error| {
        LifecycleError::InvalidConfiguration(format!(
            "could not resolve HCS boot disk {}: {error}",
            path.display()
        ))
    })
}

#[cfg(target_os = "windows")]
fn validate_boot_file(path: &Path, label: &str) -> Result<PathBuf, LifecycleError> {
    if !path.is_file() {
        return Err(LifecycleError::InvalidConfiguration(format!(
            "HCS {label} file does not exist or is not a file: {}",
            path.display()
        )));
    }
    path.canonicalize().map_err(|error| {
        LifecycleError::InvalidConfiguration(format!(
            "could not resolve HCS {label} file {}: {error}",
            path.display()
        ))
    })
}

#[cfg(target_os = "windows")]
mod native {
    use super::{
        build_compute_system_configuration, has_hresult, hcs_error, path_as_str,
        validate_boot_disk, validate_boot_file, with_cleanup,
    };
    use rux_hypervisor::{LifecycleError, VmConfig, VmState};
    use std::collections::BTreeMap;
    use std::ffi::{c_void, CString};
    use std::path::PathBuf;

    type HcsHandle = *mut c_void;
    type HcsProcedure = unsafe extern "system" fn() -> isize;
    type CreateOperation = unsafe extern "system" fn(*mut c_void, *const c_void) -> HcsHandle;
    type CloseOperation = unsafe extern "system" fn(HcsHandle);
    type CreateComputeSystem = unsafe extern "system" fn(
        *const u16,
        *const u16,
        HcsHandle,
        *const c_void,
        *mut HcsHandle,
    ) -> i32;
    type ComputeSystemOperation =
        unsafe extern "system" fn(HcsHandle, HcsHandle, *const u16) -> i32;
    type WaitForOperation = unsafe extern "system" fn(HcsHandle, u32, *mut *mut u16) -> i32;
    type CloseComputeSystem = unsafe extern "system" fn(HcsHandle);
    type VmFileAccess = unsafe extern "system" fn(*const u16, *const u16) -> i32;

    const DEFAULT_SHUTDOWN_TIMEOUT_MS: u32 = 15_000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    struct HcsApi {
        library: usize,
        create_operation: CreateOperation,
        close_operation: CloseOperation,
        create_compute_system: CreateComputeSystem,
        start_compute_system: ComputeSystemOperation,
        shutdown_compute_system: ComputeSystemOperation,
        terminate_compute_system: ComputeSystemOperation,
        wait_for_operation: WaitForOperation,
        close_compute_system: CloseComputeSystem,
        grant_vm_access: VmFileAccess,
        revoke_vm_access: VmFileAccess,
    }

    impl HcsApi {
        fn load() -> Result<Self, LifecycleError> {
            use windows_sys::Win32::Foundation::FreeLibrary;
            use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

            let mut dll_name = "computecore.dll"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>();
            let library = unsafe { LoadLibraryW(dll_name.as_mut_ptr()) };
            if library.is_null() {
                return Err(LifecycleError::UnsupportedHost(
                    "could not load computecore.dll".into(),
                ));
            }

            let load = |name: &str| -> Result<HcsProcedure, LifecycleError> {
                let name = CString::new(name).map_err(|_| {
                    LifecycleError::Initialization("invalid HCS symbol name".into())
                })?;
                unsafe { super::super::get_proc_address(library, name.as_ptr()) }.ok_or_else(|| {
                    LifecycleError::UnsupportedHost(format!(
                        "required computecore.dll export {} is unavailable",
                        name.to_string_lossy()
                    ))
                })
            };

            let loaded = (|| {
                Ok(Self {
                    library: library as usize,
                    create_operation: unsafe {
                        std::mem::transmute::<HcsProcedure, CreateOperation>(load(
                            "HcsCreateOperation",
                        )?)
                    },
                    close_operation: unsafe {
                        std::mem::transmute::<HcsProcedure, CloseOperation>(load(
                            "HcsCloseOperation",
                        )?)
                    },
                    create_compute_system: unsafe {
                        std::mem::transmute::<HcsProcedure, CreateComputeSystem>(load(
                            "HcsCreateComputeSystem",
                        )?)
                    },
                    start_compute_system: unsafe {
                        std::mem::transmute::<HcsProcedure, ComputeSystemOperation>(load(
                            "HcsStartComputeSystem",
                        )?)
                    },
                    shutdown_compute_system: unsafe {
                        std::mem::transmute::<HcsProcedure, ComputeSystemOperation>(load(
                            "HcsShutDownComputeSystem",
                        )?)
                    },
                    terminate_compute_system: unsafe {
                        std::mem::transmute::<HcsProcedure, ComputeSystemOperation>(load(
                            "HcsTerminateComputeSystem",
                        )?)
                    },
                    wait_for_operation: unsafe {
                        std::mem::transmute::<HcsProcedure, WaitForOperation>(load(
                            "HcsWaitForOperationResult",
                        )?)
                    },
                    close_compute_system: unsafe {
                        std::mem::transmute::<HcsProcedure, CloseComputeSystem>(load(
                            "HcsCloseComputeSystem",
                        )?)
                    },
                    grant_vm_access: unsafe {
                        std::mem::transmute::<HcsProcedure, VmFileAccess>(load("HcsGrantVmAccess")?)
                    },
                    revoke_vm_access: unsafe {
                        std::mem::transmute::<HcsProcedure, VmFileAccess>(load(
                            "HcsRevokeVmAccess",
                        )?)
                    },
                })
            })();

            if loaded.is_err() {
                unsafe { FreeLibrary(library) };
            }
            loaded
        }

        fn new_operation(&self) -> Result<HcsHandle, LifecycleError> {
            let operation =
                unsafe { (self.create_operation)(std::ptr::null_mut(), std::ptr::null()) };
            if operation.is_null() {
                Err(LifecycleError::Initialization(
                    "HcsCreateOperation returned a null handle".into(),
                ))
            } else {
                Ok(operation)
            }
        }

        fn wait(
            &self,
            operation: HcsHandle,
            action: &str,
            timeout_ms: u32,
        ) -> Result<(), LifecycleError> {
            let mut result_document = std::ptr::null_mut();
            let result =
                unsafe { (self.wait_for_operation)(operation, timeout_ms, &mut result_document) };
            let details = unsafe { read_result_document(result_document) };
            if !result_document.is_null() {
                unsafe {
                    LocalFree(result_document.cast());
                }
            }
            unsafe {
                (self.close_operation)(operation);
            }
            if result == 0 {
                Ok(())
            } else {
                Err(hcs_error(action, result, &details))
            }
        }

        fn create_system(
            &self,
            config: &VmConfig,
            timeout_ms: u32,
        ) -> Result<(HcsHandle, Vec<PathBuf>), LifecycleError> {
            let mut resolved_config = config.clone();
            if let Some(path) = &config.boot_disk_path {
                let canonical_disk = validate_boot_disk(path)?;
                resolved_config.boot_disk_path = Some(canonical_disk.clone());
            } else {
                if super::super::read_windows_build() < 18286 {
                    return Err(LifecycleError::UnsupportedHost(
                        "HCS LinuxKernelDirect requires Windows build 18286 or newer".into(),
                    ));
                }
                resolved_config.kernel_path = Some(validate_boot_file(
                    config.kernel_path.as_deref().ok_or_else(|| {
                        LifecycleError::InvalidConfiguration(
                            "Linux direct boot requires a kernel file".into(),
                        )
                    })?,
                    "kernel",
                )?);
                resolved_config.initrd_path = Some(validate_boot_file(
                    config.initrd_path.as_deref().ok_or_else(|| {
                        LifecycleError::InvalidConfiguration(
                            "Linux direct boot requires an initrd file".into(),
                        )
                    })?,
                    "initrd",
                )?);
                if let Some(data_disk_path) = config.data_disk_path.as_deref() {
                    resolved_config.data_disk_path = Some(validate_boot_disk(data_disk_path)?);
                }
            }
            let document = build_compute_system_configuration(&resolved_config)?;
            let id = wide(&config.name);
            let access_paths = vm_access_paths(&resolved_config);
            let mut granted_paths = Vec::with_capacity(access_paths.len());
            for path in access_paths {
                let path_string =
                    path_as_str(&path, "HCS boot artifact path must be valid Unicode")?;
                let path_wide = wide(path_string);
                let grant_result =
                    unsafe { (self.grant_vm_access)(id.as_ptr(), path_wide.as_ptr()) };
                if grant_result != 0 {
                    let error = hcs_error("HcsGrantVmAccess", grant_result, "");
                    return Err(with_cleanup(
                        error,
                        self.revoke_access_paths(&id, &granted_paths),
                    ));
                }
                granted_paths.push(path);
            }
            let document = wide(&document);
            let operation = match self.new_operation() {
                Ok(operation) => operation,
                Err(error) => {
                    return Err(with_cleanup(
                        error,
                        self.revoke_access_paths(&id, &granted_paths),
                    ));
                }
            };
            let mut system = std::ptr::null_mut();
            let create_result = unsafe {
                (self.create_compute_system)(
                    id.as_ptr(),
                    document.as_ptr(),
                    operation,
                    std::ptr::null(),
                    &mut system,
                )
            };
            if create_result != 0 {
                if !system.is_null() {
                    unsafe {
                        (self.close_compute_system)(system);
                    }
                }
                unsafe {
                    (self.close_operation)(operation);
                }
                let error = hcs_error("HcsCreateComputeSystem", create_result, "");
                return Err(with_cleanup(
                    error,
                    self.revoke_access_paths(&id, &granted_paths),
                ));
            }
            if system.is_null() {
                unsafe {
                    (self.close_operation)(operation);
                }
                let error = LifecycleError::Operation(
                    "HcsCreateComputeSystem returned a null system handle".into(),
                );
                return Err(with_cleanup(
                    error,
                    self.revoke_access_paths(&id, &granted_paths),
                ));
            }
            if let Err(error) = self.wait(operation, "HcsCreateComputeSystem", timeout_ms) {
                unsafe {
                    (self.close_compute_system)(system);
                }
                return Err(with_cleanup(
                    error,
                    self.revoke_access_paths(&id, &granted_paths),
                ));
            }
            Ok((system, granted_paths))
        }

        fn revoke_access(&self, id: &[u16], disk_path: &[u16]) -> Result<(), LifecycleError> {
            let result = unsafe { (self.revoke_vm_access)(id.as_ptr(), disk_path.as_ptr()) };
            if result == 0 {
                Ok(())
            } else {
                Err(LifecycleError::Cleanup(format!(
                    "HcsRevokeVmAccess failed with HRESULT 0x{:08X}",
                    result as u32
                )))
            }
        }

        fn revoke_access_paths(&self, id: &[u16], paths: &[PathBuf]) -> Result<(), LifecycleError> {
            let mut errors = Vec::new();
            for path in paths {
                match path_as_str(path, "HCS boot artifact path must be valid Unicode") {
                    Ok(path) => {
                        if let Err(error) = self.revoke_access(id, &wide(path)) {
                            errors.push(format!("{path}: {error}"));
                        }
                    }
                    Err(error) => errors.push(format!("{}: {error}", path.display())),
                }
            }
            if errors.is_empty() {
                Ok(())
            } else {
                Err(LifecycleError::Cleanup(errors.join("; ")))
            }
        }

        fn run_system_operation(
            &self,
            system: HcsHandle,
            action: &str,
            operation_fn: ComputeSystemOperation,
            timeout_ms: u32,
        ) -> Result<(), LifecycleError> {
            let operation = self.new_operation()?;
            let result = unsafe { operation_fn(system, operation, std::ptr::null()) };
            if result != 0 {
                unsafe {
                    (self.close_operation)(operation);
                }
                return Err(hcs_error(action, result, ""));
            }
            self.wait(operation, action, timeout_ms)
        }
    }

    impl Drop for HcsApi {
        fn drop(&mut self) {
            use windows_sys::Win32::Foundation::FreeLibrary;
            unsafe {
                FreeLibrary(self.library as *mut c_void);
            }
        }
    }

    struct VmEntry {
        config: VmConfig,
        system: Option<usize>,
        granted_paths: Vec<PathBuf>,
        state: VmState,
    }

    pub(crate) struct HcsVmBackend {
        api: HcsApi,
        systems: BTreeMap<String, VmEntry>,
    }

    impl HcsVmBackend {
        pub(crate) fn load() -> Result<Self, LifecycleError> {
            Ok(Self {
                api: HcsApi::load()?,
                systems: BTreeMap::new(),
            })
        }

        pub(crate) fn create(
            &mut self,
            config: VmConfig,
            timeout_ms: u32,
        ) -> Result<VmState, LifecycleError> {
            let mut config = config;
            config.validate()?;
            if let Some(boot_disk_path) = config.boot_disk_path.as_deref() {
                config.boot_disk_path = Some(validate_boot_disk(boot_disk_path)?);
            } else if config.kernel_path.is_some() {
                if super::super::read_windows_build() < 18286 {
                    return Err(LifecycleError::UnsupportedHost(
                        "HCS LinuxKernelDirect requires Windows build 18286 or newer".into(),
                    ));
                }
                config.kernel_path = Some(validate_boot_file(
                    config.kernel_path.as_deref().ok_or_else(|| {
                        LifecycleError::InvalidConfiguration(
                            "Linux direct boot requires a kernel file".into(),
                        )
                    })?,
                    "kernel",
                )?);
                config.initrd_path = Some(validate_boot_file(
                    config.initrd_path.as_deref().ok_or_else(|| {
                        LifecycleError::InvalidConfiguration(
                            "Linux direct boot requires an initrd file".into(),
                        )
                    })?,
                    "initrd",
                )?);
                if let Some(data_disk_path) = config.data_disk_path.as_deref() {
                    config.data_disk_path = Some(validate_boot_disk(data_disk_path)?);
                }
            } else {
                return Err(LifecycleError::InvalidConfiguration(
                    "HCS Linux VMs require a bootable VHDX or Linux direct-boot kernel/initrd"
                        .into(),
                ));
            }
            if self.systems.contains_key(&config.name) {
                return Err(LifecycleError::AlreadyExists(config.name));
            }
            let (system, granted_paths) = self.api.create_system(&config, timeout_ms)?;
            self.systems.insert(
                config.name.clone(),
                VmEntry {
                    config,
                    system: Some(system as usize),
                    granted_paths,
                    state: VmState::Created,
                },
            );
            Ok(VmState::Created)
        }

        pub(crate) fn start(
            &mut self,
            name: &str,
            timeout_ms: u32,
        ) -> Result<VmState, LifecycleError> {
            let entry = self
                .systems
                .get_mut(name)
                .ok_or_else(|| LifecycleError::NotFound(name.to_string()))?;
            if !matches!(entry.state, VmState::Created | VmState::Stopped) {
                return Err(LifecycleError::InvalidTransition {
                    vm: name.to_string(),
                    from: entry.state,
                    to: VmState::Running,
                });
            }
            if entry.system.is_none() {
                let (system, granted_paths) = self.api.create_system(&entry.config, timeout_ms)?;
                entry.system = Some(system as usize);
                entry.granted_paths = granted_paths;
            }
            let system = entry.system.ok_or_else(|| {
                LifecycleError::Operation("HCS system handle was not created".into())
            })? as HcsHandle;
            if let Err(error) = self.api.run_system_operation(
                system,
                "HcsStartComputeSystem",
                self.api.start_compute_system,
                timeout_ms,
            ) {
                entry.state = VmState::Failed;
                return Err(error);
            }
            entry.state = VmState::Running;
            Ok(VmState::Running)
        }

        pub(crate) fn stop(
            &mut self,
            name: &str,
            timeout_ms: u32,
        ) -> Result<VmState, LifecycleError> {
            let entry = self
                .systems
                .get_mut(name)
                .ok_or_else(|| LifecycleError::NotFound(name.to_string()))?;
            if entry.state != VmState::Running {
                return Err(LifecycleError::InvalidTransition {
                    vm: name.to_string(),
                    from: entry.state,
                    to: VmState::Stopped,
                });
            }
            let system = entry.system.ok_or_else(|| {
                LifecycleError::Operation("running HCS VM has no system handle".into())
            })? as HcsHandle;
            let shutdown_result = self.api.run_system_operation(
                system,
                "HcsShutDownComputeSystem",
                self.api.shutdown_compute_system,
                timeout_ms,
            );
            if let Err(error) = shutdown_result {
                if has_hresult(&error, 0x8007_0032) {
                    eprintln!(
                        "HCS guest '{name}' does not support HcsShutDownComputeSystem; using forced termination"
                    );
                    if let Err(terminate_error) = self.api.run_system_operation(
                        system,
                        "HcsTerminateComputeSystem shutdown fallback",
                        self.api.terminate_compute_system,
                        timeout_ms,
                    ) {
                        entry.state = VmState::Failed;
                        return Err(with_cleanup(error, Err(terminate_error)));
                    }
                } else {
                    entry.state = VmState::Failed;
                    return Err(error);
                }
            }
            unsafe {
                (self.api.close_compute_system)(system);
            }
            entry.system = None;
            entry.state = VmState::Stopped;
            if !entry.granted_paths.is_empty() {
                self.api
                    .revoke_access_paths(&wide(&entry.config.name), &entry.granted_paths)?;
                entry.granted_paths.clear();
            }
            Ok(VmState::Stopped)
        }

        pub(crate) fn status(&self, name: &str) -> Result<VmState, LifecycleError> {
            self.systems
                .get(name)
                .map(|entry| entry.state)
                .ok_or_else(|| LifecycleError::NotFound(name.to_string()))
        }

        pub(crate) fn console_pipe_path(
            &self,
            name: &str,
        ) -> Result<Option<std::path::PathBuf>, LifecycleError> {
            self.systems
                .get(name)
                .map(|entry| entry.config.console_pipe_path.clone())
                .ok_or_else(|| LifecycleError::NotFound(name.to_string()))
        }

        pub(crate) fn delete(&mut self, name: &str) -> Result<(), LifecycleError> {
            let entry = self
                .systems
                .get_mut(name)
                .ok_or_else(|| LifecycleError::NotFound(name.to_string()))?;
            if entry.state == VmState::Running {
                return Err(LifecycleError::InvalidTransition {
                    vm: name.to_string(),
                    from: VmState::Running,
                    to: VmState::Deleted,
                });
            }
            if let Some(system) = entry.system {
                let system = system as HcsHandle;
                if entry.state == VmState::Failed {
                    self.api.run_system_operation(
                        system,
                        "HcsTerminateComputeSystem",
                        self.api.terminate_compute_system,
                        DEFAULT_SHUTDOWN_TIMEOUT_MS,
                    )?;
                }
                unsafe {
                    (self.api.close_compute_system)(system);
                }
                entry.system = None;
                entry.state = VmState::Stopped;
            }
            if !entry.granted_paths.is_empty() {
                self.api
                    .revoke_access_paths(&wide(&entry.config.name), &entry.granted_paths)?;
                entry.granted_paths.clear();
            }
            self.systems.remove(name);
            Ok(())
        }
    }

    impl Drop for HcsVmBackend {
        fn drop(&mut self) {
            for (name, entry) in &self.systems {
                if let Some(system) = entry.system {
                    unsafe {
                        (self.api.close_compute_system)(system as HcsHandle);
                    }
                }
                if !entry.granted_paths.is_empty() {
                    if let Err(error) = self
                        .api
                        .revoke_access_paths(&wide(name), &entry.granted_paths)
                    {
                        eprintln!(
                            "Rux could not revoke HCS boot disk access for VM '{name}': {error}"
                        );
                    }
                }
            }
        }
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn vm_access_paths(config: &VmConfig) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        for path in [
            config.boot_disk_path.as_ref(),
            config.data_disk_path.as_ref(),
            config.kernel_path.as_ref(),
            config.initrd_path.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        paths
    }

    unsafe fn read_result_document(document: *const u16) -> String {
        if document.is_null() {
            return String::new();
        }
        let mut length = 0;
        while length < 16_384 && unsafe { *document.add(length) } != 0 {
            length += 1;
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(document, length) })
    }
}

#[cfg(target_os = "windows")]
pub(super) use native::HcsVmBackend;

#[cfg(test)]
mod tests {
    use super::*;
    use rux_hypervisor::{LifecycleError, VmConfig};

    #[test]
    fn maps_hcs_access_denials_to_actionable_privilege_errors() {
        for result in [0x8007_0005u32, 0x8037_011Bu32] {
            let error = hcs_error("HcsCreateComputeSystem", result as i32, "");
            match error {
                LifecycleError::PrivilegeRequired(message) => {
                    assert!(message.contains("Hyper-V Administrators"));
                    assert!(message.contains(&format!("0x{result:08X}")));
                }
                other => panic!("expected actionable privilege error, got {other}"),
            }
        }
        assert!(matches!(
            hcs_error("HcsStartComputeSystem", 0x8007_0006u32 as i32, ""),
            LifecycleError::Operation(_)
        ));
    }

    #[test]
    fn generated_hcs_document_has_uefi_disk_and_resource_settings() {
        let config = VmConfig {
            name: "rux-test".into(),
            cpus: 2,
            memory_mb: 1024,
            boot_disk_path: Some(PathBuf::from(r"C:\Rux\linux.vhdx")),
            data_disk_path: None,
            kernel_path: None,
            initrd_path: None,
            kernel_cmdline: None,
            console_pipe_path: None,
        };
        let document: serde_json::Value =
            serde_json::from_str(&build_compute_system_configuration(&config).unwrap()).unwrap();

        assert_eq!(document["SchemaVersion"]["Major"], 2);
        assert_eq!(document["SchemaVersion"]["Minor"], 1);
        assert_eq!(
            document["ShouldTerminateOnLastHandleClosed"],
            serde_json::Value::Bool(true)
        );
        assert_eq!(
            document["VirtualMachine"]["ComputeTopology"]["Processor"]["Count"],
            2
        );
        assert_eq!(
            document["VirtualMachine"]["ComputeTopology"]["Memory"]["SizeInMB"],
            1024
        );
        assert_eq!(
            document["VirtualMachine"]["Devices"]["Scsi"]["Primary disk"]["Attachments"]["0"]
                ["Path"],
            r"C:\Rux\linux.vhdx"
        );
        let chipset = document["VirtualMachine"]["Chipset"]
            .as_object()
            .expect("UEFI chipset object");
        assert!(chipset.contains_key("Uefi"));
        assert!(!chipset.contains_key("LinuxKernelDirect"));
    }

    #[test]
    fn generated_hcs_document_configures_linux_kernel_direct_boot_and_serial() {
        let config = VmConfig {
            name: "rux-linux-direct".into(),
            cpus: 2,
            memory_mb: 512,
            boot_disk_path: None,
            data_disk_path: None,
            kernel_path: Some(PathBuf::from(r"C:\Rux\vmlinuz-virt")),
            initrd_path: Some(PathBuf::from(r"C:\Rux\initramfs.cpio.gz")),
            kernel_cmdline: Some("console=ttyS0,115200 rdinit=/init panic=-1".into()),
            console_pipe_path: Some(PathBuf::from(r"\\.\pipe\rux-linux-direct")),
        };
        let document: serde_json::Value =
            serde_json::from_str(&build_compute_system_configuration(&config).unwrap()).unwrap();

        assert_eq!(document["SchemaVersion"]["Minor"], 2);
        assert_eq!(
            document["VirtualMachine"]["Chipset"]["LinuxKernelDirect"]["KernelFilePath"],
            r"C:\Rux\vmlinuz-virt"
        );
        assert_eq!(
            document["VirtualMachine"]["Chipset"]["LinuxKernelDirect"]["InitRdPath"],
            r"C:\Rux\initramfs.cpio.gz"
        );
        assert_eq!(
            document["VirtualMachine"]["Devices"]["ComPorts"]["0"]["NamedPipe"],
            r"\\.\pipe\rux-linux-direct"
        );
        assert_eq!(
            document["VirtualMachine"]["Chipset"]["LinuxKernelDirect"]["KernelCmdLine"],
            "console=ttyS0,115200 rdinit=/init panic=-1"
        );
        assert_eq!(
            document["VirtualMachine"]["ComputeTopology"]["Processor"]["Count"],
            2
        );
        assert_eq!(
            document["VirtualMachine"]["ComputeTopology"]["Memory"]["SizeInMB"],
            512
        );
        let chipset = document["VirtualMachine"]["Chipset"]
            .as_object()
            .expect("direct-boot chipset object");
        assert!(chipset.contains_key("LinuxKernelDirect"));
        assert!(!chipset.contains_key("Uefi"));
    }

    #[test]
    fn direct_boot_data_disk_is_selected_as_linux_sda() {
        let mut config = VmConfig {
            name: "rux-linux-data".into(),
            cpus: 1,
            memory_mb: 512,
            boot_disk_path: None,
            data_disk_path: Some(PathBuf::from(r"C:\Rux\data.vhdx")),
            kernel_path: Some(PathBuf::from(r"C:\Rux\vmlinuz")),
            initrd_path: Some(PathBuf::from(r"C:\Rux\initrd.cpio.gz")),
            kernel_cmdline: None,
            console_pipe_path: Some(PathBuf::from(r"\\.\pipe\rux-linux-data")),
        };
        let document: serde_json::Value =
            serde_json::from_str(&build_compute_system_configuration(&config).expect("HCS config"))
                .expect("valid HCS JSON");
        assert_eq!(
            document["VirtualMachine"]["Chipset"]["LinuxKernelDirect"]["KernelCmdLine"],
            format!("{DEFAULT_LINUX_KERNEL_CMDLINE} rux.data_disk=/dev/sda")
        );
        assert_eq!(
            document["VirtualMachine"]["Devices"]["Scsi"]["Data disk"]["Attachments"]["0"]["Path"],
            r"C:\Rux\data.vhdx"
        );

        config.kernel_cmdline = Some("console=ttyS0,115200 rux.data_disk=/dev/sdb".into());
        assert!(matches!(
            build_compute_system_configuration(&config),
            Err(LifecycleError::InvalidConfiguration(_))
        ));

        config.kernel_cmdline = Some(format!("console=ttyS0,115200 {}", "x".repeat(4090)));
        assert!(matches!(
            linux_kernel_cmdline(&config),
            Err(LifecycleError::InvalidConfiguration(message))
                if message.contains("exceeds 4096 bytes")
        ));
    }

    #[test]
    fn hcs_document_rejects_missing_or_non_vhdx_boot_disks() {
        let mut config = VmConfig {
            name: "rux-test".into(),
            cpus: 1,
            memory_mb: 512,
            boot_disk_path: None,
            data_disk_path: None,
            kernel_path: None,
            initrd_path: None,
            kernel_cmdline: None,
            console_pipe_path: None,
        };
        assert!(matches!(
            build_compute_system_configuration(&config),
            Err(LifecycleError::InvalidConfiguration(_))
        ));

        config.boot_disk_path = Some(PathBuf::from(r"C:\Rux\linux.raw"));
        assert!(matches!(
            build_compute_system_configuration(&config),
            Err(LifecycleError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn direct_boot_requires_a_local_serial_pipe_and_console_argument() {
        let mut config = VmConfig {
            name: "rux-linux-direct".into(),
            cpus: 1,
            memory_mb: 512,
            boot_disk_path: None,
            data_disk_path: None,
            kernel_path: Some(PathBuf::from(r"C:\Rux\vmlinuz-virt")),
            initrd_path: Some(PathBuf::from(r"C:\Rux\initramfs.cpio.gz")),
            kernel_cmdline: Some("rdinit=/init".into()),
            console_pipe_path: Some(PathBuf::from(r"\\.\pipe\rux-linux-direct")),
        };
        assert!(matches!(
            build_compute_system_configuration(&config),
            Err(LifecycleError::InvalidConfiguration(_))
        ));

        config.kernel_cmdline = Some("console=ttyS0,115200 rdinit=/init".into());
        config.console_pipe_path = Some(PathBuf::from(r"C:\Rux\not-a-pipe"));
        assert!(matches!(
            build_compute_system_configuration(&config),
            Err(LifecycleError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn cleanup_failure_keeps_primary_and_cleanup_errors_distinguishable() {
        let primary = hcs_error(
            "HcsCreateComputeSystem",
            0x8007_000Du32 as i32,
            "invalid config",
        );
        let combined = with_cleanup(
            primary,
            Err(LifecycleError::Operation("close failed".into())),
        );
        let message = combined.to_string();
        assert!(message.contains("operation error: VM operation failed:"));
        assert!(message.contains("0x8007000D"));
        assert!(message.contains("cleanup error: VM operation failed: close failed"));
    }

    #[test]
    fn recognizes_only_the_unsupported_shutdown_hresult_for_fallback() {
        let unsupported = hcs_error("HcsShutDownComputeSystem", 0x8007_0032u32 as i32, "");
        let other = hcs_error("HcsShutDownComputeSystem", 0x8007_0005u32 as i32, "");
        assert!(has_hresult(&unsupported, 0x8007_0032));
        assert!(!has_hresult(&other, 0x8007_0032));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn direct_boot_grants_access_to_kernel_and_initrd() {
        let config = VmConfig {
            name: "rux-direct-boot".into(),
            cpus: 2,
            memory_mb: 1024,
            boot_disk_path: None,
            data_disk_path: None,
            kernel_path: Some(PathBuf::from(r"C:\Rux\linux")),
            initrd_path: Some(PathBuf::from(r"C:\Rux\initrd")),
            kernel_cmdline: None,
            console_pipe_path: Some(PathBuf::from(r"\\.\pipe\rux-test")),
        };
        assert_eq!(
            native::vm_access_paths(&config),
            [
                PathBuf::from(r"C:\Rux\linux"),
                PathBuf::from(r"C:\Rux\initrd")
            ]
        );
    }

    #[test]
    fn direct_boot_attaches_optional_persistent_data_vhdx() {
        let config = VmConfig {
            name: "rux-data-disk".into(),
            cpus: 1,
            memory_mb: 512,
            boot_disk_path: None,
            data_disk_path: Some(PathBuf::from(r"C:\Rux\data.vhdx")),
            kernel_path: Some(PathBuf::from(r"C:\Rux\vmlinuz")),
            initrd_path: Some(PathBuf::from(r"C:\Rux\initrd.cpio.gz")),
            kernel_cmdline: None,
            console_pipe_path: Some(PathBuf::from(r"\\.\pipe\rux-data-disk")),
        };
        let document: serde_json::Value =
            serde_json::from_str(&build_compute_system_configuration(&config).unwrap()).unwrap();
        assert!(document["VirtualMachine"]["Chipset"]["LinuxKernelDirect"].is_object());
        assert!(document["VirtualMachine"]["Chipset"]["Uefi"].is_null());
        assert_eq!(
            document["VirtualMachine"]["Devices"]["Scsi"]["Data disk"]["Attachments"]["0"]["Path"],
            r"C:\Rux\data.vhdx"
        );

        let mut invalid_config = config;
        invalid_config.data_disk_path = Some(PathBuf::from(r"C:\Rux\data.raw"));
        assert!(matches!(
            build_compute_system_configuration(&invalid_config),
            Err(LifecycleError::InvalidConfiguration(_))
        ));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn rejects_missing_persistent_data_vhdx_before_hcs_creation() {
        let path =
            std::env::temp_dir().join(format!("rux-missing-data-disk-{}.vhdx", std::process::id()));
        assert!(matches!(
            validate_boot_disk(&path),
            Err(LifecycleError::InvalidConfiguration(message))
                if message.contains("does not exist")
        ));
    }
}
