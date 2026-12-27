use rux_core::{BackendKind, Platform, PlatformCapabilities, RuxError, RuxErrorKind};

pub struct WindowsPlatform;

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
        let virtualization_dll_present = std::path::Path::new(&system_root)
            .join("System32")
            .join("vmcompute.dll")
            .is_file();

        Ok(PlatformCapabilities {
            os_name: "Microsoft Windows".to_string(),
            os_build,
            architecture,
            hypervisor_detected: virtualization_dll_present,
            virtualization_dll_present,
            backend: if os_build >= 18362 && virtualization_dll_present {
                BackendKind::WindowsHypervisorPlatform
            } else {
                BackendKind::Unavailable
            },
        })
    }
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
}
