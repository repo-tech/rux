use std::{fmt, path::Path};

#[cfg(target_os = "windows")]
const FOLDER_KEY: &str = r"Software\Classes\Directory\shell\OpenInRux";
#[cfg(target_os = "windows")]
const FOLDER_CMD_KEY: &str = r"Software\Classes\Directory\shell\OpenInRux\command";
#[cfg(target_os = "windows")]
const BG_KEY: &str = r"Software\Classes\Directory\Background\shell\OpenInRux";
#[cfg(target_os = "windows")]
const BG_CMD_KEY: &str = r"Software\Classes\Directory\Background\shell\OpenInRux\command";
const MENU_LABEL: &str = "Open in Rux";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerStatus {
    pub folder_entry_registered: bool,
    pub background_entry_registered: bool,
    pub command: Option<String>,
}

#[derive(Debug)]
pub enum ExplorerError {
    UnsupportedPlatform,
    Registry { operation: &'static str, code: u32 },
    InvalidPath(String),
}

impl fmt::Display for ExplorerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedPlatform => {
                write!(f, "Windows Explorer integration requires Windows")
            }
            Self::Registry { operation, code } => write!(
                f,
                "failed to update HKCU Explorer context menu ({operation}): Windows error {code}"
            ),
            Self::InvalidPath(message) => {
                write!(f, "Rux executable path is not valid: {message}")
            }
        }
    }
}

impl std::error::Error for ExplorerError {}

/// Registers per-user `Open in Rux` context menu entries under `HKCU`.
///
/// No administrator privileges are required. Works natively in Windows 10 and
/// under the classic context menu ("Show more options") in Windows 11.
pub fn install_explorer_menu(rux_exe: &Path) -> Result<(), ExplorerError> {
    if !rux_exe.is_absolute() {
        return Err(ExplorerError::InvalidPath(
            "executable path must be absolute".to_owned(),
        ));
    }
    let exe_str = rux_exe.to_str().ok_or_else(|| {
        ExplorerError::InvalidPath("executable path must be valid UTF-8".to_owned())
    })?;
    let folder_cmd = format!("\"{exe_str}\" path \"%1\"");
    let bg_cmd = format!("\"{exe_str}\" path \"%V\"");

    #[cfg(target_os = "windows")]
    {
        write_default_string(FOLDER_KEY, MENU_LABEL)?;
        write_named_string(FOLDER_KEY, "Icon", exe_str)?;
        write_default_string(FOLDER_CMD_KEY, &folder_cmd)?;

        write_default_string(BG_KEY, MENU_LABEL)?;
        write_named_string(BG_KEY, "Icon", exe_str)?;
        write_default_string(BG_CMD_KEY, &bg_cmd)?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (folder_cmd, bg_cmd, MENU_LABEL);
        Err(ExplorerError::UnsupportedPlatform)
    }
}

/// Removes only Rux's own `HKCU` context menu entries without touching any
/// unrelated registry keys.
pub fn uninstall_explorer_menu() -> Result<(), ExplorerError> {
    #[cfg(target_os = "windows")]
    {
        delete_key_if_present(FOLDER_CMD_KEY)?;
        delete_key_if_present(FOLDER_KEY)?;
        delete_key_if_present(BG_CMD_KEY)?;
        delete_key_if_present(BG_KEY)?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(ExplorerError::UnsupportedPlatform)
    }
}

/// Reports whether Rux's per-user Explorer context menu entries are registered.
pub fn explorer_menu_status() -> Result<ExplorerStatus, ExplorerError> {
    #[cfg(target_os = "windows")]
    {
        let folder_cmd = read_default_string(FOLDER_CMD_KEY)?;
        let bg_cmd = read_default_string(BG_CMD_KEY)?;
        Ok(ExplorerStatus {
            folder_entry_registered: folder_cmd.is_some(),
            background_entry_registered: bg_cmd.is_some(),
            command: folder_cmd.or(bg_cmd),
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(ExplorerError::UnsupportedPlatform)
    }
}

#[cfg(target_os = "windows")]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn write_default_string(subkey: &str, value: &str) -> Result<(), ExplorerError> {
    write_named_string(subkey, "", value)
}

#[cfg(target_os = "windows")]
fn write_named_string(subkey: &str, name: &str, value: &str) -> Result<(), ExplorerError> {
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY_CURRENT_USER, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let subkey_w = wide(subkey);
    let mut key = ptr::null_mut();
    let create_code = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            ptr::null(),
            &mut key,
            ptr::null_mut(),
        )
    };
    if create_code != 0 {
        return Err(ExplorerError::Registry {
            operation: "RegCreateKeyExW",
            code: create_code,
        });
    }

    let name_w = wide(name);
    let value_w = wide(value);
    let bytes = (value_w.len() * std::mem::size_of::<u16>()) as u32;
    let set_code = unsafe {
        RegSetValueExW(
            key,
            if name.is_empty() {
                ptr::null()
            } else {
                name_w.as_ptr()
            },
            0,
            REG_SZ,
            value_w.as_ptr().cast(),
            bytes,
        )
    };
    unsafe { RegCloseKey(key) };
    if set_code != 0 {
        return Err(ExplorerError::Registry {
            operation: "RegSetValueExW",
            code: set_code,
        });
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn read_default_string(subkey: &str) -> Result<Option<String>, ExplorerError> {
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };

    const ERROR_FILE_NOT_FOUND: u32 = 2;

    let subkey_w = wide(subkey);
    let mut key = ptr::null_mut();
    let open_code =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut key) };
    if open_code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if open_code != 0 {
        return Err(ExplorerError::Registry {
            operation: "RegOpenKeyExW",
            code: open_code,
        });
    }
    let mut size: u32 = 0;
    let mut kind: u32 = REG_SZ;
    let probe = unsafe {
        RegQueryValueExW(
            key,
            ptr::null(),
            ptr::null_mut(),
            &mut kind,
            ptr::null_mut(),
            &mut size,
        )
    };
    if probe == ERROR_FILE_NOT_FOUND || size == 0 {
        unsafe { RegCloseKey(key) };
        return Ok(None);
    }
    if probe != 0 {
        unsafe { RegCloseKey(key) };
        return Err(ExplorerError::Registry {
            operation: "RegQueryValueExW",
            code: probe,
        });
    }
    let words = (size as usize).div_ceil(2);
    let mut buffer = vec![0u16; words];
    let read_code = unsafe {
        RegQueryValueExW(
            key,
            ptr::null(),
            ptr::null_mut(),
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    unsafe { RegCloseKey(key) };
    if read_code != 0 {
        return Err(ExplorerError::Registry {
            operation: "RegQueryValueExW",
            code: read_code,
        });
    }
    let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    Ok(Some(String::from_utf16_lossy(&buffer[..len])))
}

#[cfg(target_os = "windows")]
fn delete_key_if_present(subkey: &str) -> Result<(), ExplorerError> {
    use windows_sys::Win32::System::Registry::{RegDeleteKeyW, HKEY_CURRENT_USER};

    const ERROR_FILE_NOT_FOUND: u32 = 2;

    let subkey_w = wide(subkey);
    let code = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, subkey_w.as_ptr()) };
    if code == 0 || code == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(ExplorerError::Registry {
            operation: "RegDeleteKeyW",
            code,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_relative_executable_path() {
        assert!(matches!(
            install_explorer_menu(Path::new("rux.exe")),
            Err(ExplorerError::InvalidPath(_))
        ));
    }
}
