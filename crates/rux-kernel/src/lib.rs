mod cache;
mod initramfs;

pub use cache::{
    BootArtifactCache, CacheError, CacheStats, CacheStatus, CacheVerifyReport, CachedArtifact,
    INITRAMFS_BUILDER_VERSION,
};
pub use initramfs::{
    build_ubuntu_initramfs, build_ubuntu_initramfs_with_profile, inspect_initramfs,
    InitramfsArtifactInfo, InitramfsError, InitramfsProfile, UbuntuRootfsInfo,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelArtifact {
    pub id: String,
    pub version: String,
    pub source_url: String,
    pub sha256: Option<String>,
    pub path: PathBuf,
}

impl KernelArtifact {
    pub fn verify(&self) -> Result<(), KernelError> {
        let file = File::open(&self.path).map_err(|error| KernelError::Read {
            path: self.path.clone(),
            source: error,
        })?;
        let mut reader = BufReader::new(file);
        let mut digest = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let count = reader
                .read(&mut buffer)
                .map_err(|error| KernelError::Read {
                    path: self.path.clone(),
                    source: error,
                })?;
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        let actual = format!("{:x}", digest.finalize());
        if let Some(expected) = &self.sha256 {
            if !expected.eq_ignore_ascii_case(&actual) {
                return Err(KernelError::ChecksumMismatch {
                    path: self.path.clone(),
                    expected: expected.clone(),
                    actual,
                });
            }
        }
        Ok(())
    }

    pub fn from_path(id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            id: id.into(),
            version: "user-provided".to_string(),
            source_url: "local-file".to_string(),
            sha256: None,
            path: path.into(),
        }
    }
}

#[derive(Debug, Error)]
pub enum KernelError {
    #[error("could not read kernel artifact {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("kernel checksum mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        actual: String,
    },
}

pub fn verify_kernel_file(path: &Path) -> Result<String, KernelError> {
    let artifact = KernelArtifact::from_path("probe", path);
    artifact.verify()?;
    let file = File::open(path).map_err(|error| KernelError::Read {
        path: path.to_path_buf(),
        source: error,
    })?;
    let mut reader = BufReader::new(file);
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| KernelError::Read {
                path: path.to_path_buf(),
                source: error,
            })?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_matching_and_rejects_mismatching_checksum() {
        let directory = std::env::temp_dir();
        let path = directory.join(format!("rux-kernel-test-{}.bin", std::process::id()));
        std::fs::write(&path, b"kernel-test").unwrap();
        let checksum = verify_kernel_file(&path).unwrap();
        let artifact = KernelArtifact {
            id: "test".to_string(),
            version: "test".to_string(),
            source_url: "local".to_string(),
            sha256: Some(checksum),
            path: path.clone(),
        };
        assert!(artifact.verify().is_ok());
        let mut mismatch = artifact.clone();
        mismatch.sha256 = Some("0".repeat(64));
        assert!(matches!(
            mismatch.verify(),
            Err(KernelError::ChecksumMismatch { .. })
        ));
        std::fs::remove_file(path).unwrap();
    }
}
