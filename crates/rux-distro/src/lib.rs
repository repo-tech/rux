use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DistroKind {
    Alpine,
    Debian,
    Ubuntu,
}

impl DistroKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Alpine => "alpine",
            Self::Debian => "debian",
            Self::Ubuntu => "ubuntu",
        }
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
            kind: DistroKind::Debian,
            status: "manual-image-import".to_string(),
            official_source: "https://www.debian.org/CD/cloud/".to_string(),
        },
        DistroCatalogEntry {
            kind: DistroKind::Ubuntu,
            status: "manual-image-import".to_string(),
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
        assert_eq!(names, vec!["alpine", "debian", "ubuntu"]);
    }

    #[test]
    fn image_validation_rejects_missing_file() {
        let path = std::env::temp_dir().join("rux-definitely-missing-distro-image");
        assert!(validate_image_path(&path).is_err());
    }
}
