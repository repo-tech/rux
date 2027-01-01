use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Describes how a guest VM was shut down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShutdownMode {
    GuestGraceful,
    HcsGraceful,
    HcsForced,
}

impl std::fmt::Display for ShutdownMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GuestGraceful => f.write_str("guest-graceful"),
            Self::HcsGraceful => f.write_str("hcs-graceful"),
            Self::HcsForced => f.write_str("hcs-forced"),
        }
    }
}

/// Persistent metadata for a guest managed by a running `rux guest` host process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestRecord {
    pub name: String,
    pub pid: u32,
    pub control_pipe: PathBuf,
    pub kernel_path: PathBuf,
    pub initrd_path: PathBuf,
    /// Optional preformatted ext4 VHDX attached to a direct-boot guest; retained for restart.
    #[serde(default)]
    pub data_disk_path: Option<PathBuf>,
    pub cpus: u32,
    pub memory_mb: u32,
    pub state: crate::VmState,
    pub started_at_epoch_s: u64,
    pub shutdown_mode: Option<ShutdownMode>,
    pub idle_shutdown_seconds: u64,
}

/// JSON-line control request sent from `rux guest exec/stop/status` to a live guest host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GuestControlRequest {
    Status,
    Exec {
        command: String,
        timeout_seconds: u64,
    },
    Stop {
        timeout_seconds: u64,
    },
}

/// JSON-line control response returned by a live guest host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GuestControlResponse {
    Status {
        record: GuestRecord,
    },
    ExecResult {
        stdout: String,
        exit_code: i32,
    },
    Stopped {
        shutdown_mode: ShutdownMode,
        elapsed_ms: u64,
    },
    Error {
        message: String,
    },
}

/// File-backed registry of active/known Rux guests (no always-on daemon required).
pub struct GuestRegistry {
    root: PathBuf,
}

impl GuestRegistry {
    pub fn open_default() -> Self {
        let base = env::var_os("RUX_STATE_DIR")
            .map(PathBuf::from)
            .or_else(|| env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Rux")))
            .unwrap_or_else(|| env::temp_dir().join("rux-state"));
        Self::new(base.join("guests"))
    }

    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn record_path(&self, name: &str) -> PathBuf {
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.root.join(format!("{safe}.json"))
    }

    pub fn save(&self, record: &GuestRecord) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        let path = self.record_path(&record.name);
        let data = serde_json::to_vec_pretty(record)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let tmp = self
            .root
            .join(format!("{}.{}.tmp", record.name, record.pid));
        fs::write(&tmp, data)?;
        if path.exists() {
            fs::remove_file(&path)?;
        }
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load(&self, name: &str) -> io::Result<Option<GuestRecord>> {
        let path = self.record_path(name);
        if !path.is_file() {
            return Ok(None);
        }
        let data = fs::read(&path)?;
        let record = serde_json::from_slice(&data)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(Some(record))
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        let path = self.record_path(name);
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn list(&self) -> io::Result<Vec<GuestRecord>> {
        if !self.root.is_dir() {
            return Ok(Vec::new());
        }
        let mut records = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(record) = serde_json::from_slice::<GuestRecord>(&bytes) {
                    records.push(record);
                }
            }
        }
        records.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(records)
    }
}

pub fn now_epoch_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Returns the deterministic local named-pipe path for controlling a live guest.
pub fn control_pipe_path(name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    PathBuf::from(format!(r"\\.\pipe\rux-ctl-{safe}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        env::temp_dir().join(format!(
            "rux-guest-state-{label}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn saves_lists_and_removes_guest_records() {
        let dir = temp_dir("crud");
        let registry = GuestRegistry::new(&dir);
        let record = GuestRecord {
            name: "ubuntu-dev".to_owned(),
            pid: 4242,
            control_pipe: control_pipe_path("ubuntu-dev"),
            kernel_path: PathBuf::from("vmlinuz"),
            initrd_path: PathBuf::from("initrd.cpio.gz"),
            data_disk_path: Some(PathBuf::from("rootfs.vhdx")),
            cpus: 1,
            memory_mb: 384,
            state: crate::VmState::Running,
            started_at_epoch_s: 123456,
            shutdown_mode: None,
            idle_shutdown_seconds: 300,
        };
        registry.save(&record).unwrap();
        let loaded = registry.load("ubuntu-dev").unwrap().expect("record");
        assert_eq!(loaded, record);
        assert_eq!(registry.list().unwrap().len(), 1);
        registry.remove("ubuntu-dev").unwrap();
        assert!(registry.list().unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn control_protocol_round_trips_json() {
        let req = GuestControlRequest::Exec {
            command: "cat /proc/sys/kernel/random/boot_id".to_owned(),
            timeout_seconds: 30,
        };
        let encoded = serde_json::to_string(&req).unwrap();
        let decoded: GuestControlRequest = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, req);

        let resp = GuestControlResponse::Stopped {
            shutdown_mode: ShutdownMode::GuestGraceful,
            elapsed_ms: 412,
        };
        let resp_json = serde_json::to_string(&resp).unwrap();
        let resp_decoded: GuestControlResponse = serde_json::from_str(&resp_json).unwrap();
        assert_eq!(resp_decoded, resp);
    }

    #[test]
    fn older_guest_records_load_without_a_data_disk_path() {
        let mut record = serde_json::json!({
            "name": "ubuntu-dev",
            "pid": 4242,
            "control_pipe": r"\\.\pipe\rux-ctl-ubuntu-dev",
            "kernel_path": "vmlinuz",
            "initrd_path": "initrd.cpio.gz",
            "cpus": 1,
            "memory_mb": 512,
            "state": "Running",
            "started_at_epoch_s": 123456,
            "shutdown_mode": null,
            "idle_shutdown_seconds": 300
        });
        record.as_object_mut().unwrap().remove("data_disk_path");

        let loaded: GuestRecord = serde_json::from_value(record).unwrap();
        assert_eq!(loaded.data_disk_path, None);
    }

    #[test]
    fn rejects_corrupted_guest_state_instead_of_defaulting_fields() {
        let dir = temp_dir("corrupt");
        let registry = GuestRegistry::new(&dir);
        fs::create_dir_all(registry.root()).unwrap();
        fs::write(registry.root().join("ubuntu-dev.json"), b"{not-json").unwrap();

        let error = registry
            .load("ubuntu-dev")
            .expect_err("corrupted state must not load");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(registry.list().unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
