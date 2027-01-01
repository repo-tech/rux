use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use thiserror::Error;

const MANIFEST_FILE: &str = "manifest.json";
const STATS_FILE: &str = "stats.json";

/// Current fingerprint for initramfs generation output compatibility.
/// Bump this whenever the generated init script or systemd units change.
pub const INITRAMFS_BUILDER_VERSION: &str = "rux-initramfs-v6";

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("cache I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("cache metadata error: {0}")]
    Metadata(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedArtifact {
    pub rootfs_sha256: String,
    pub builder_version: String,
    pub initramfs_sha256: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub created_at_epoch_s: u64,
    pub build_duration_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub invalidations: u64,
    pub errors: u64,
    pub total_ms_saved: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheStatus {
    pub directory: PathBuf,
    pub entry_count: usize,
    pub total_bytes: u64,
    pub stats: CacheStats,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheVerifyReport {
    pub valid: usize,
    pub missing: usize,
    pub corrupted: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CacheManifest {
    entries: BTreeMap<String, CachedArtifact>,
}

/// Content-addressed boot artifact cache for generated initramfs images.
pub struct BootArtifactCache {
    root: PathBuf,
}

impl BootArtifactCache {
    pub fn open_default() -> Result<Self, CacheError> {
        let base = env::var_os("RUX_CACHE_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Rux").join("cache"))
            })
            .unwrap_or_else(|| env::temp_dir().join("rux-cache"));
        Ok(Self::new(base))
    }

    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn cache_key(rootfs_sha256: &str, builder_version: &str) -> String {
        let mut digest = Sha256::new();
        digest.update(rootfs_sha256.to_ascii_lowercase().as_bytes());
        digest.update(b":");
        digest.update(builder_version.as_bytes());
        format!("{:x}", digest.finalize())
    }

    /// Looks up a cached initramfs and verifies its on-disk SHA-256 checksum.
    /// Corrupted or incompatible entries are invalidated immediately.
    pub fn lookup(
        &self,
        rootfs_sha256: &str,
        builder_version: &str,
    ) -> Result<Option<CachedArtifact>, CacheError> {
        let key = Self::cache_key(rootfs_sha256, builder_version);
        let mut manifest = self.load_manifest()?;
        let mut stats = self.load_stats()?;

        let Some(entry) = manifest.entries.get(&key).cloned() else {
            stats.misses += 1;
            self.save_stats(&stats)?;
            return Ok(None);
        };

        if entry.builder_version != builder_version || !entry.path.is_file() {
            manifest.entries.remove(&key);
            stats.invalidations += 1;
            stats.misses += 1;
            self.save_manifest(&manifest)?;
            self.save_stats(&stats)?;
            return Ok(None);
        }

        match sha256_file(&entry.path) {
            Ok(actual) if actual.eq_ignore_ascii_case(&entry.initramfs_sha256) => {
                stats.hits += 1;
                stats.total_ms_saved += entry.build_duration_ms;
                self.save_stats(&stats)?;
                Ok(Some(entry))
            }
            Ok(_) => {
                // Hash mismatch: treat as corruption and invalidate.
                let _ = fs::remove_file(&entry.path);
                manifest.entries.remove(&key);
                stats.invalidations += 1;
                stats.errors += 1;
                stats.misses += 1;
                self.save_manifest(&manifest)?;
                self.save_stats(&stats)?;
                Ok(None)
            }
            Err(_) => {
                manifest.entries.remove(&key);
                stats.invalidations += 1;
                stats.errors += 1;
                stats.misses += 1;
                self.save_manifest(&manifest)?;
                self.save_stats(&stats)?;
                Ok(None)
            }
        }
    }

    /// Stores a generated initramfs in the cache by copying it to a
    /// content-addressed filename and recording its checksum.
    pub fn store(
        &self,
        rootfs_sha256: &str,
        builder_version: &str,
        source_initramfs: &Path,
        build_duration_ms: u64,
    ) -> Result<CachedArtifact, CacheError> {
        fs::create_dir_all(&self.root)?;
        let key = Self::cache_key(rootfs_sha256, builder_version);
        let initramfs_sha256 = sha256_file(source_initramfs)?;
        let cached_path = self.root.join(format!("{key}.cpio.gz"));
        let temp_path = self.root.join(format!("{key}.{}.tmp", std::process::id()));
        fs::copy(source_initramfs, &temp_path)?;
        if cached_path.exists() {
            fs::remove_file(&cached_path)?;
        }
        fs::rename(&temp_path, &cached_path)?;
        let size_bytes = fs::metadata(&cached_path)?.len();
        let entry = CachedArtifact {
            rootfs_sha256: rootfs_sha256.to_ascii_lowercase(),
            builder_version: builder_version.to_owned(),
            initramfs_sha256,
            path: cached_path,
            size_bytes,
            created_at_epoch_s: now_epoch_seconds(),
            build_duration_ms,
        };
        let mut manifest = self.load_manifest()?;
        manifest.entries.insert(key, entry.clone());
        self.save_manifest(&manifest)?;
        Ok(entry)
    }

    pub fn status(&self) -> Result<CacheStatus, CacheError> {
        let manifest = self.load_manifest()?;
        let stats = self.load_stats()?;
        let total_bytes = manifest
            .entries
            .values()
            .map(|entry| entry.size_bytes)
            .sum();
        Ok(CacheStatus {
            directory: self.root.clone(),
            entry_count: manifest.entries.len(),
            total_bytes,
            stats,
        })
    }

    pub fn clear(&self) -> Result<usize, CacheError> {
        let manifest = self.load_manifest()?;
        let removed = manifest.entries.len();
        for entry in manifest.entries.values() {
            if entry.path.exists() {
                fs::remove_file(&entry.path)?;
            }
        }
        if self.root.exists() {
            let manifest_path = self.root.join(MANIFEST_FILE);
            if manifest_path.exists() {
                fs::remove_file(manifest_path)?;
            }
            let stats_path = self.root.join(STATS_FILE);
            if stats_path.exists() {
                fs::remove_file(stats_path)?;
            }
        }
        Ok(removed)
    }

    /// Verifies every cached artifact against its recorded SHA-256 checksum.
    pub fn verify(&self) -> Result<CacheVerifyReport, CacheError> {
        let manifest = self.load_manifest()?;
        let mut report = CacheVerifyReport::default();
        for entry in manifest.entries.values() {
            if !entry.path.is_file() {
                report.missing += 1;
                continue;
            }
            match sha256_file(&entry.path) {
                Ok(actual) if actual.eq_ignore_ascii_case(&entry.initramfs_sha256) => {
                    report.valid += 1;
                }
                Ok(_) | Err(_) => {
                    report.corrupted += 1;
                }
            }
        }
        Ok(report)
    }

    /// Evicts oldest cached entries until total cache size is at or below `max_bytes`.
    pub fn clean(&self, max_bytes: u64) -> Result<usize, CacheError> {
        let mut manifest = self.load_manifest()?;
        let mut total_bytes: u64 = manifest
            .entries
            .values()
            .map(|entry| entry.size_bytes)
            .sum();
        if total_bytes <= max_bytes {
            return Ok(0);
        }
        let mut order: Vec<(String, u64, u64, PathBuf)> = manifest
            .entries
            .iter()
            .map(|(key, entry)| {
                (
                    key.clone(),
                    entry.created_at_epoch_s,
                    entry.size_bytes,
                    entry.path.clone(),
                )
            })
            .collect();
        order.sort_by_key(|item| item.1);

        let mut evicted = 0usize;
        for (key, _, size_bytes, path) in order {
            if total_bytes <= max_bytes {
                break;
            }
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
            manifest.entries.remove(&key);
            total_bytes = total_bytes.saturating_sub(size_bytes);
            evicted += 1;
        }
        self.save_manifest(&manifest)?;
        Ok(evicted)
    }

    fn load_manifest(&self) -> Result<CacheManifest, CacheError> {
        let path = self.root.join(MANIFEST_FILE);
        if !path.is_file() {
            return Ok(CacheManifest::default());
        }
        let data = fs::read_to_string(&path)?;
        serde_json::from_str(&data).map_err(|error| CacheError::Metadata(error.to_string()))
    }

    fn save_manifest(&self, manifest: &CacheManifest) -> Result<(), CacheError> {
        fs::create_dir_all(&self.root)?;
        let path = self.root.join(MANIFEST_FILE);
        let data = serde_json::to_string_pretty(manifest)
            .map_err(|error| CacheError::Metadata(error.to_string()))?;
        fs::write(path, data)?;
        Ok(())
    }

    fn load_stats(&self) -> Result<CacheStats, CacheError> {
        let path = self.root.join(STATS_FILE);
        if !path.is_file() {
            return Ok(CacheStats::default());
        }
        let data = fs::read_to_string(&path)?;
        serde_json::from_str(&data).map_err(|error| CacheError::Metadata(error.to_string()))
    }

    fn save_stats(&self, stats: &CacheStats) -> Result<(), CacheError> {
        fs::create_dir_all(&self.root)?;
        let path = self.root.join(STATS_FILE);
        let data = serde_json::to_string_pretty(stats)
            .map_err(|error| CacheError::Metadata(error.to_string()))?;
        fs::write(path, data)?;
        Ok(())
    }
}

fn sha256_file(path: &Path) -> Result<String, CacheError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn now_epoch_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "rux-cache-test-{label}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn stores_hits_invalidates_corruption_and_clears() {
        let dir = temp_dir("lifecycle");
        let source = temp_dir("source.cpio.gz");
        fs::write(&source, b"initramfs-bytes").unwrap();

        let cache = BootArtifactCache::new(&dir);
        assert!(cache
            .lookup("abc", INITRAMFS_BUILDER_VERSION)
            .unwrap()
            .is_none());

        let stored = cache
            .store("abc", INITRAMFS_BUILDER_VERSION, &source, 42_000)
            .unwrap();
        let hit = cache
            .lookup("abc", INITRAMFS_BUILDER_VERSION)
            .unwrap()
            .expect("cache hit");
        assert_eq!(hit.initramfs_sha256, stored.initramfs_sha256);

        let status = cache.status().unwrap();
        assert_eq!(status.entry_count, 1);
        assert_eq!(status.stats.hits, 1);
        assert_eq!(status.stats.misses, 1);
        assert_eq!(status.stats.total_ms_saved, 42_000);

        // Corrupt the cached artifact and confirm auto-invalidation.
        fs::write(&stored.path, b"corrupted!").unwrap();
        assert!(cache
            .lookup("abc", INITRAMFS_BUILDER_VERSION)
            .unwrap()
            .is_none());
        let status_after = cache.status().unwrap();
        assert_eq!(status_after.entry_count, 0);
        assert_eq!(status_after.stats.invalidations, 1);
        assert_eq!(status_after.stats.errors, 1);

        assert_eq!(cache.clear().unwrap(), 0);
        let _ = fs::remove_file(source);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn different_builder_version_misses_cache() {
        let dir = temp_dir("version");
        let source = temp_dir("source-v.cpio.gz");
        fs::write(&source, b"initramfs-v1").unwrap();

        let cache = BootArtifactCache::new(&dir);
        cache.store("deadbeef", "v1", &source, 1000).unwrap();
        assert!(cache.lookup("deadbeef", "v2").unwrap().is_none());
        assert_eq!(cache.status().unwrap().entry_count, 1);

        let _ = cache.clear();
        let _ = fs::remove_file(source);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn verify_and_clean_enforce_integrity_and_budget() {
        let dir = temp_dir("verify-clean");
        let source_a = temp_dir("source-a.cpio.gz");
        let source_b = temp_dir("source-b.cpio.gz");
        fs::write(&source_a, vec![b'a'; 1024]).unwrap();
        fs::write(&source_b, vec![b'b'; 1024]).unwrap();

        let cache = BootArtifactCache::new(&dir);
        cache.store("aaa", "v1", &source_a, 10).unwrap();
        cache.store("bbb", "v1", &source_b, 20).unwrap();

        let report = cache.verify().unwrap();
        assert_eq!(report.valid, 2);
        assert_eq!(report.missing, 0);
        assert_eq!(report.corrupted, 0);

        // Budget allows only one 1024-byte entry.
        let evicted = cache.clean(1024).unwrap();
        assert_eq!(evicted, 1);
        assert_eq!(cache.status().unwrap().entry_count, 1);

        let _ = cache.clear();
        let _ = fs::remove_file(source_a);
        let _ = fs::remove_file(source_b);
        let _ = fs::remove_dir_all(dir);
    }
}
