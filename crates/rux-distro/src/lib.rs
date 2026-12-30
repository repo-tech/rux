use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DistroKind {
    Alpine,
    Arch,
    Debian,
    Fedora,
    Ubuntu,
}

impl DistroKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Alpine => "alpine",
            Self::Arch => "arch",
            Self::Debian => "debian",
            Self::Fedora => "fedora",
            Self::Ubuntu => "ubuntu",
        }
    }
}

/// Detected Linux init system inside a root filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InitSystemKind {
    Systemd,
    OpenRc,
    SysVinit,
    Minimal,
    Unknown,
}

/// Infers the init system from normalized relative paths inside a rootfs.
pub fn detect_init_system(paths: &[&str]) -> InitSystemKind {
    let has = |needle: &str| paths.contains(&needle);
    if has("usr/lib/systemd/systemd") || has("lib/systemd/systemd") {
        InitSystemKind::Systemd
    } else if has("sbin/openrc-init") || has("usr/sbin/openrc-init") || has("sbin/openrc") {
        InitSystemKind::OpenRc
    } else if has("etc/inittab") && (has("sbin/init") || has("usr/sbin/init")) {
        InitSystemKind::SysVinit
    } else if has("init") {
        InitSystemKind::Minimal
    } else {
        InitSystemKind::Unknown
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistroArtifact {
    pub kind: DistroKind,
    pub version: String,
    pub official_source: Option<String>,
    pub image_path: PathBuf,
    pub sha256: Option<String>,
}

impl DistroArtifact {
    pub fn validate(&self) -> Result<(), DistroError> {
        if self.version.trim().is_empty() {
            return Err(DistroError::InvalidManifest(
                "distribution version must not be empty".to_string(),
            ));
        }
        if !self.image_path.is_file() {
            return Err(DistroError::ImageNotFound(
                self.image_path.display().to_string(),
            ));
        }
        Ok(())
    }
}

pub fn catalog() -> Vec<DistroCatalogEntry> {
    vec![
        DistroCatalogEntry {
            kind: DistroKind::Alpine,
            status: "manual-image-import".to_string(),
            official_source: "https://alpinelinux.org/downloads/".to_string(),
        },
        DistroCatalogEntry {
            kind: DistroKind::Arch,
            status: "planned".to_string(),
            official_source: "https://archlinux.org/download/".to_string(),
        },
        DistroCatalogEntry {
            kind: DistroKind::Debian,
            status: "manual-image-import".to_string(),
            official_source: "https://www.debian.org/CD/cloud/".to_string(),
        },
        DistroCatalogEntry {
            kind: DistroKind::Fedora,
            status: "planned".to_string(),
            official_source: "https://fedoraproject.org/cloud/download/".to_string(),
        },
        DistroCatalogEntry {
            kind: DistroKind::Ubuntu,
            status: "verified-direct-boot-27.04".to_string(),
            official_source: "https://cloud-images.ubuntu.com/".to_string(),
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistroCatalogEntry {
    pub kind: DistroKind,
    pub status: String,
    pub official_source: String,
}

#[derive(Debug, Error)]
pub enum DistroError {
    #[error("invalid distribution manifest: {0}")]
    InvalidManifest(String),
    #[error("distribution image was not found: {0}")]
    ImageNotFound(String),
    #[error("distribution image path is unsafe: {0}")]
    UnsafePath(String),
}

pub fn validate_image_path(path: &Path) -> Result<PathBuf, DistroError> {
    let absolute = path
        .canonicalize()
        .map_err(|_| DistroError::ImageNotFound(path.display().to_string()))?;
    if absolute.file_name().is_none() {
        return Err(DistroError::UnsafePath(absolute.display().to_string()));
    }
    Ok(absolute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_supported_distribution_names() {
        let names = catalog()
            .into_iter()
            .map(|entry| entry.kind.name())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["alpine", "arch", "debian", "fedora", "ubuntu"]);
    }

    #[test]
    fn detects_init_systems_without_assuming_systemd() {
        assert_eq!(
            detect_init_system(&["usr/lib/systemd/systemd", "usr/bin/bash"]),
            InitSystemKind::Systemd
        );
        assert_eq!(
            detect_init_system(&["sbin/openrc-init", "bin/busybox"]),
            InitSystemKind::OpenRc
        );
        assert_eq!(
            detect_init_system(&["etc/inittab", "sbin/init"]),
            InitSystemKind::SysVinit
        );
        assert_eq!(detect_init_system(&["init"]), InitSystemKind::Minimal);
        assert_eq!(detect_init_system(&["README"]), InitSystemKind::Unknown);
    }

    #[test]
    fn image_validation_rejects_missing_file() {
        let path = std::env::temp_dir().join("rux-definitely-missing-distro-image");
        assert!(validate_image_path(&path).is_err());
    }
}
