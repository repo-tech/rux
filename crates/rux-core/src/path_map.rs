use std::fmt;

/// Default Linux mount prefix for Windows drives.
pub const WINDOWS_MOUNT_ROOT: &str = "/mnt";

/// Errors returned when translating between Windows and Linux paths.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathMapError {
    #[error("path must not be empty")]
    Empty,
    #[error("path contains a NUL character")]
    ContainsNul,
    #[error("unsupported Windows path '{0}': expected a drive-letter path such as C:\\dir")]
    UnsupportedWindowsPath(String),
    #[error("unsupported Linux path '{0}': expected a path under {WINDOWS_MOUNT_ROOT}/<drive>")]
    UnsupportedLinuxPath(String),
}

/// Converts a Windows drive-letter path to its predictable Linux guest path.
///
/// Examples:
/// - `C:\Projects\demo` -> `/mnt/c/Projects/demo`
/// - `D:\My Folder\नमस्ते` -> `/mnt/d/My Folder/नमस्ते`
/// - `\\?\C:\work` -> `/mnt/c/work`
///
/// UNC paths (`\\server\share`) and relative paths are rejected rather than
/// guessing an unsafe mapping.
pub fn windows_to_linux_path(input: &str) -> Result<String, PathMapError> {
    if input.is_empty() {
        return Err(PathMapError::Empty);
    }
    if input.contains('\0') {
        return Err(PathMapError::ContainsNul);
    }
    let trimmed = input
        .strip_prefix(r"\\?\")
        .or_else(|| input.strip_prefix("//?/"))
        .unwrap_or(input);

    let mut chars = trimmed.chars();
    let drive = chars
        .next()
        .filter(|character| character.is_ascii_alphabetic())
        .ok_or_else(|| PathMapError::UnsupportedWindowsPath(input.to_owned()))?;
    if chars.next() != Some(':') {
        return Err(PathMapError::UnsupportedWindowsPath(input.to_owned()));
    }
    let rest = chars.as_str();
    if !rest.is_empty() && !rest.starts_with('\\') && !rest.starts_with('/') {
        return Err(PathMapError::UnsupportedWindowsPath(input.to_owned()));
    }

    let drive_lower = drive.to_ascii_lowercase();
    let normalized_rest = rest
        .replace('\\', "/")
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("/");

    if normalized_rest.is_empty() {
        Ok(format!("{WINDOWS_MOUNT_ROOT}/{drive_lower}"))
    } else {
        Ok(format!(
            "{WINDOWS_MOUNT_ROOT}/{drive_lower}/{normalized_rest}"
        ))
    }
}

/// Converts a `/mnt/<drive>/...` guest path back to a Windows drive-letter path.
pub fn linux_to_windows_path(input: &str) -> Result<String, PathMapError> {
    if input.is_empty() {
        return Err(PathMapError::Empty);
    }
    if input.contains('\0') {
        return Err(PathMapError::ContainsNul);
    }
    let prefix = format!("{WINDOWS_MOUNT_ROOT}/");
    let after_root = input
        .strip_prefix(&prefix)
        .ok_or_else(|| PathMapError::UnsupportedLinuxPath(input.to_owned()))?;

    let mut parts = after_root.splitn(2, '/');
    let drive_segment = parts.next().unwrap_or("");
    let mut drive_chars = drive_segment.chars();
    let drive = drive_chars
        .next()
        .filter(|character| character.is_ascii_alphabetic())
        .ok_or_else(|| PathMapError::UnsupportedLinuxPath(input.to_owned()))?;
    if drive_chars.next().is_some() {
        return Err(PathMapError::UnsupportedLinuxPath(input.to_owned()));
    }

    let drive_upper = drive.to_ascii_uppercase();
    let rest = parts.next().unwrap_or("");
    let segments = rest
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    if segments.is_empty() {
        Ok(format!("{drive_upper}:\\"))
    } else {
        Ok(format!("{drive_upper}:\\{}", segments.join("\\")))
    }
}

/// Represents a paired Windows host path and its guest mount path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedPath {
    pub windows: String,
    pub linux: String,
}

impl MappedPath {
    pub fn from_windows(path: impl Into<String>) -> Result<Self, PathMapError> {
        let windows = path.into();
        let linux = windows_to_linux_path(&windows)?;
        Ok(Self { windows, linux })
    }
}

impl fmt::Display for MappedPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} -> {}", self.windows, self.linux)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_windows_paths_with_spaces_and_unicode() {
        assert_eq!(
            windows_to_linux_path(r"C:\Projects\demo").unwrap(),
            "/mnt/c/Projects/demo"
        );
        assert_eq!(
            windows_to_linux_path(r"D:\My Folder\नमस्ते\file name.txt").unwrap(),
            "/mnt/d/My Folder/नमस्ते/file name.txt"
        );
        assert_eq!(
            windows_to_linux_path(r"\\?\C:\work\sub\").unwrap(),
            "/mnt/c/work/sub"
        );
        assert_eq!(windows_to_linux_path(r"E:\").unwrap(), "/mnt/e");
    }

    #[test]
    fn rejects_unc_relative_and_nul_paths() {
        assert!(windows_to_linux_path("").is_err());
        assert!(windows_to_linux_path(r"\\server\share\dir").is_err());
        assert!(windows_to_linux_path("relative\\path").is_err());
        assert!(windows_to_linux_path("C:relative").is_err());
        assert!(windows_to_linux_path("C:\\bad\0path").is_err());
    }

    #[test]
    fn round_trips_linux_to_windows_paths() {
        assert_eq!(
            linux_to_windows_path("/mnt/c/Projects/demo").unwrap(),
            r"C:\Projects\demo"
        );
        assert_eq!(linux_to_windows_path("/mnt/d").unwrap(), r"D:\");
        assert_eq!(linux_to_windows_path("/mnt/d/").unwrap(), r"D:\");
        assert!(linux_to_windows_path("/home/root").is_err());
        assert!(linux_to_windows_path("/mnt/data/foo").is_err());
    }
}
