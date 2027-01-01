use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path},
};
use tar::Archive;
use thiserror::Error;

const MAX_FILE_SIZE: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 200_000;
const MAX_PATH_SIZE: usize = 65_535;
const MAX_TOTAL_PATH_BYTES: usize = 16 * 1024 * 1024;
const MAX_CPIO_FILE_SIZE: u64 = u32::MAX as u64;
const MAX_INITRAMFS_UNCOMPRESSED_SIZE: u64 = 512 * 1024 * 1024;

const INIT_SCRIPT: &[u8] = br#"#!/bin/sh
set -eux
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
exec >/dev/console 2>&1
fail() {
    printf 'RUX: initramfs setup failed: %s\n' "$*" >/dev/console
    exit 1
}
ensure_dir() {
    path=$1
    if ! mkdir -p "$path"; then
        printf 'RUX: mkdir failed for %s\n' "$path" >/dev/console
        return 1
    fi
    if [ ! -d "$path" ]; then
        printf 'RUX: expected directory is missing after mkdir: %s\n' "$path" >/dev/console
        printf 'RUX: /proc/mounts:\n' >/dev/console
        cat /proc/mounts >/dev/console 2>&1 || true
        printf 'RUX: /dev listing:\n' >/dev/console
        ls -la /dev >/dev/console 2>&1 || true
        printf 'RUX: trying mkdir -v %s\n' "$path" >/dev/console
        mkdir -v "$path" >/dev/console 2>&1 || true
    fi
    if [ ! -d "$path" ]; then
        return 1
    fi
    printf 'RUX: directory ready: %s\n' "$path" >/dev/console
}
ensure_dir /proc || fail 'cannot create /proc'
ensure_dir /sys || fail 'cannot create /sys'
ensure_dir /dev || fail 'cannot create /dev'
ensure_dir /run || fail 'cannot create /run'
mount -t proc proc /proc || fail 'cannot mount proc on /proc'
mount -t sysfs sysfs /sys || fail 'cannot mount sysfs on /sys'
if ! grep -qs ' /dev devtmpfs ' /proc/mounts; then
    mount -t devtmpfs devtmpfs /dev || fail 'cannot mount devtmpfs on /dev'
fi
ensure_dir /dev/pts || fail 'cannot create /dev/pts after devtmpfs mount'
ensure_dir /sys/fs/cgroup || fail 'cannot create /sys/fs/cgroup'
if [ ! -d /dev/pts ]; then
    fail '/dev/pts is not a directory immediately before devpts mount'
fi
mount -t devpts devpts /dev/pts || fail 'cannot mount devpts on validated /dev/pts'
mount -t tmpfs -o mode=0755,nosuid,nodev tmpfs /run || fail 'cannot mount tmpfs on /run'
if ! mount -t cgroup2 cgroup2 /sys/fs/cgroup; then
    printf 'RUX: cgroup2 mount unavailable; continuing to systemd\n' >/dev/console
fi
data_disk=
for argument in $(cat /proc/cmdline); do
    case "$argument" in
        rux.data_disk=*) data_disk=${argument#rux.data_disk=} ;;
    esac
done
if [ -n "$data_disk" ]; then
    case "$data_disk" in
        /dev/sd[a-z]) ;;
        *) fail "unsupported data disk device: $data_disk" ;;
    esac
    if [ ! -b "$data_disk" ]; then
        fail "configured data disk device is missing: $data_disk"
    fi
    ensure_dir /mnt/rux-data || fail 'cannot create data disk mountpoint'
    mount -t ext4 -o noatime "$data_disk" /mnt/rux-data || fail 'cannot mount preformatted ext4 data disk'
    printf 'RUX: mounted data disk %s at /mnt/rux-data\n' "$data_disk" >/dev/console
fi
exec /usr/lib/systemd/systemd
"#;

const READY_SERVICE: &[u8] = br#"[Unit]
Description=Signal Rux guest readiness on the serial console
After=systemd-remount-fs.service
Before=serial-getty@ttyS0.service

[Service]
Type=oneshot
ExecStart=/bin/sh -c "printf '__RUX_GUEST_INIT_READY__\n' > /dev/ttyS0"

[Install]
WantedBy=multi-user.target
"#;

const SERIAL_GETTY_OVERRIDE: &[u8] = br#"[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin root --noclear --keep-baud 115200,38400,9600 %I vt100
"#;

const SERIAL_CONSOLE_SERVICE: &[u8] = br#"[Unit]
Description=Rux Serial Console on ttyS0
After=rux-guest-ready.service
ConditionPathExists=/dev/ttyS0
IgnoreOnIsolate=yes

[Service]
ExecStart=-/sbin/agetty --autologin root --noclear --keep-baud 115200,38400,9600 ttyS0 vt100
Type=idle
Restart=always
StandardInput=tty
StandardOutput=tty
TTYPath=/dev/ttyS0
TTYReset=yes
TTYVHangup=yes
IgnoreSIGPIPE=no
SendSIGHUP=yes

[Install]
WantedBy=multi-user.target
"#;

const SHELL_READY_PROFILE: &[u8] = br#"case $- in
    *i*) printf '__RUX_GUEST_READY__\n' > /dev/ttyS0 ;;
esac
"#;

#[derive(Debug, Error)]
pub enum InitramfsError {
    #[error("I/O error while building initramfs: {0}")]
    Io(#[from] io::Error),
    #[error("invalid root filesystem archive: {0}")]
    Archive(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UbuntuRootfsInfo {
    pub version: String,
    pub sha256: String,
}

/// Measured metadata for a generated or cached initramfs artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitramfsArtifactInfo {
    /// SHA-256 of the compressed artifact bytes.
    pub sha256: String,
    pub compressed_size_bytes: u64,
    pub uncompressed_size_bytes: u64,
}

/// Contents policy for a generated Ubuntu initramfs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitramfsProfile {
    /// Preserve the complete validated Ubuntu root filesystem.
    Standard,
    /// Omit documentation, rebuildable package caches, and udev hardware data.
    LowMemory,
}

/// Verifies the gzip stream and measures an initramfs artifact from disk.
pub fn inspect_initramfs(path: &Path) -> Result<InitramfsArtifactInfo, InitramfsError> {
    let mut compressed = File::open(path)?;
    let compressed_size_bytes = compressed.metadata()?.len();
    let sha256 = checksum_file(&mut compressed)?;

    let mut decoder = GzDecoder::new(File::open(path)?);
    let mut buffer = [0u8; 64 * 1024];
    let mut uncompressed_size_bytes = 0u64;
    loop {
        let count = decoder.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        uncompressed_size_bytes = uncompressed_size_bytes
            .checked_add(count as u64)
            .ok_or_else(|| InitramfsError::Archive("initramfs size overflow".to_owned()))?;
        if uncompressed_size_bytes > MAX_INITRAMFS_UNCOMPRESSED_SIZE {
            return Err(InitramfsError::Archive(format!(
                "initramfs expands beyond the {MAX_INITRAMFS_UNCOMPRESSED_SIZE}-byte inspection limit"
            )));
        }
    }

    Ok(InitramfsArtifactInfo {
        sha256,
        compressed_size_bytes,
        uncompressed_size_bytes,
    })
}

#[derive(Clone, Copy)]
struct CpioMetadata {
    mode: u32,
    uid: u32,
    gid: u32,
    mtime: u32,
    rdev_major: u32,
    rdev_minor: u32,
}

struct ArchiveEntry {
    path: String,
    data: Vec<u8>,
    metadata: CpioMetadata,
    hard_link: Option<String>,
}

/// Builds an Ubuntu initramfs after checking its expected archive checksum.
///
/// The archive is treated as untrusted input: absolute paths, parent traversal,
/// duplicate paths, unsupported entry types, and oversized files are rejected.
/// The initramfs starts Ubuntu's systemd and enables a root serial getty for the
/// HCS console. The output must not already exist.
pub fn build_ubuntu_initramfs(
    rootfs_tar_gz: &Path,
    expected_sha256: &str,
    output_path: &Path,
) -> Result<UbuntuRootfsInfo, InitramfsError> {
    build_ubuntu_initramfs_with_profile(
        rootfs_tar_gz,
        expected_sha256,
        output_path,
        InitramfsProfile::Standard,
    )
}

/// Builds an Ubuntu initramfs using an explicit contents profile.
pub fn build_ubuntu_initramfs_with_profile(
    rootfs_tar_gz: &Path,
    expected_sha256: &str,
    output_path: &Path,
    profile: InitramfsProfile,
) -> Result<UbuntuRootfsInfo, InitramfsError> {
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(InitramfsError::Archive(
            "expected root filesystem SHA-256 must contain exactly 64 hexadecimal characters"
                .to_owned(),
        ));
    }
    let mut rootfs = File::open(rootfs_tar_gz)?;
    let actual_sha256 = checksum_file(&mut rootfs)?;
    if !expected_sha256.eq_ignore_ascii_case(&actual_sha256) {
        return Err(InitramfsError::Archive(format!(
            "Ubuntu root filesystem checksum mismatch: expected {expected_sha256}, got {actual_sha256}"
        )));
    }
    rootfs.seek(SeekFrom::Start(0))?;

    let output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output_path)?;

    let version = build_archive(rootfs, output, output_path, profile)?;
    Ok(UbuntuRootfsInfo {
        version,
        sha256: actual_sha256,
    })
}

#[cfg(test)]
fn checksum(path: &Path) -> Result<String, InitramfsError> {
    let mut file = File::open(path)?;
    checksum_file(&mut file)
}

fn checksum_file(file: &mut File) -> Result<String, InitramfsError> {
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn build_archive(
    rootfs: File,
    output: File,
    output_path: &Path,
    profile: InitramfsProfile,
) -> Result<String, InitramfsError> {
    match build_archive_contents(rootfs, output, profile) {
        Ok(version) => Ok(version),
        Err(error) => match fs::remove_file(output_path) {
            Ok(()) => Err(error),
            Err(cleanup_error) => Err(InitramfsError::Archive(format!(
                "{error}; failed to remove partial initramfs {}: {cleanup_error}",
                output_path.display()
            ))),
        },
    }
}

fn build_archive_contents(
    rootfs: File,
    output: File,
    profile: InitramfsProfile,
) -> Result<String, InitramfsError> {
    let mut archive = Archive::new(GzDecoder::new(rootfs));
    let mut cpio = GzEncoder::new(output, Compression::default());
    let mut paths = HashSet::new();
    let mut seen_paths = HashSet::new();
    let mut archive_entries = Vec::new();
    let mut os_release = None;
    let mut inode = 1u32;
    let mut total_size = 0u64;
    let mut total_path_size = 0usize;
    let mut entry_count = 0usize;

    for entry in archive.entries()? {
        let mut entry = entry?;
        entry_count += 1;
        if entry_count > MAX_ENTRIES {
            return Err(InitramfsError::Archive(format!(
                "root filesystem contains more than {MAX_ENTRIES} entries"
            )));
        }

        let raw_path = entry.path()?;
        let Some(path) = normalize_archive_path(&raw_path)? else {
            continue;
        };
        let entry_type = entry.header().entry_type();
        total_path_size = total_path_size
            .checked_add(path.len())
            .ok_or_else(|| InitramfsError::Archive("root filesystem path size overflow".into()))?;
        if total_path_size > MAX_TOTAL_PATH_BYTES {
            return Err(InitramfsError::Archive(format!(
                "root filesystem paths exceed the {MAX_TOTAL_PATH_BYTES}-byte metadata limit"
            )));
        }
        if path == "init" || matches!(path.as_str(), "dev/console" | "dev/null" | "dev/tty") {
            continue;
        }
        if !seen_paths.insert(path.clone()) {
            return Err(InitramfsError::Archive(format!(
                "duplicate root filesystem path: {path}"
            )));
        }
        if should_prune_path(&path, entry_type.is_dir(), profile) {
            if entry_type.is_file() {
                let size = entry.size();
                discard_limited(&mut entry, size, &mut total_size)?;
            }
            continue;
        }
        paths.insert(path.clone());

        let mut data = Vec::new();
        let (file_type, rdev_major, rdev_minor, hard_link) = if entry_type.is_file() {
            let size = entry.size();
            read_limited(&mut entry, size, &mut data, &mut total_size)?;
            (0o100000, 0, 0, None)
        } else if entry_type.is_hard_link() {
            if entry.size() != 0 {
                return Err(InitramfsError::Archive(format!(
                    "hard link unexpectedly contains data: {path}"
                )));
            }
            let target = entry.link_name()?.ok_or_else(|| {
                InitramfsError::Archive(format!("hard link has no target: {path}"))
            })?;
            let target = normalize_archive_path(&target)?.ok_or_else(|| {
                InitramfsError::Archive(format!("hard link target is empty: {path}"))
            })?;
            total_path_size = total_path_size.checked_add(target.len()).ok_or_else(|| {
                InitramfsError::Archive("root filesystem path size overflow".into())
            })?;
            if total_path_size > MAX_TOTAL_PATH_BYTES {
                return Err(InitramfsError::Archive(format!(
                    "root filesystem paths exceed the {MAX_TOTAL_PATH_BYTES}-byte metadata limit"
                )));
            }
            (0o100000, 0, 0, Some(target))
        } else if entry_type.is_dir() {
            (0o040000, 0, 0, None)
        } else if entry_type.is_symlink() {
            let target = entry
                .link_name()?
                .ok_or_else(|| InitramfsError::Archive(format!("symlink has no target: {path}")))?
                .to_str()
                .ok_or_else(|| {
                    InitramfsError::Archive(format!("symlink target is not UTF-8: {path}"))
                })?
                .to_owned();
            if target.as_bytes().contains(&0) {
                return Err(InitramfsError::Archive(format!(
                    "symlink target contains NUL: {path}"
                )));
            }
            data.extend_from_slice(target.as_bytes());
            (0o120000, 0, 0, None)
        } else if entry_type.is_character_special() || entry_type.is_block_special() {
            let (major, minor) = device_numbers(&entry, &path)?;
            (
                if entry_type.is_character_special() {
                    0o020000
                } else {
                    0o060000
                },
                major,
                minor,
                None,
            )
        } else if entry_type.is_fifo() {
            (0o010000, 0, 0, None)
        } else {
            return Err(InitramfsError::Archive(format!(
                "unsupported root filesystem entry type for {path}"
            )));
        };

        let mode = entry
            .header()
            .mode()
            .map_err(|error| InitramfsError::Archive(error.to_string()))?;
        let uid = header_u32(entry.header().uid(), "uid", &path)?;
        let gid = header_u32(entry.header().gid(), "gid", &path)?;
        let mtime = header_u32(entry.header().mtime(), "mtime", &path)?;
        let metadata = CpioMetadata {
            mode: file_type | (mode & 0o7777),
            uid,
            gid,
            mtime,
            rdev_major,
            rdev_minor,
        };
        if path == "etc/machine-id" {
            if !entry_type.is_file() {
                return Err(InitramfsError::Archive(
                    "/etc/machine-id must be a regular file".to_owned(),
                ));
            }
            data.clear();
        }
        if path == "usr/lib/os-release" && entry_type.is_file() {
            os_release = Some(data.clone());
        }
        archive_entries.push(ArchiveEntry {
            path,
            data,
            metadata,
            hard_link,
        });
    }

    let version = validate_ubuntu_rootfs(&paths, os_release.as_deref())?;
    let reserved_paths = [
        "etc/systemd/system/getty.target.wants/serial-getty@ttyS0.service",
        "etc/systemd/system/multi-user.target.wants/rux-guest-ready.service",
        "etc/systemd/system/rux-guest-ready.service",
        "etc/systemd/system/rux-serial-console.service",
        "etc/systemd/system/multi-user.target.wants/rux-serial-console.service",
        "etc/systemd/system/serial-getty@ttyS0.service.d/override.conf",
        "etc/profile.d/rux-guest-ready.sh",
        "TRAILER!!!",
    ];
    if let Some(path) = reserved_paths.iter().find(|path| paths.contains(**path)) {
        return Err(InitramfsError::Archive(format!(
            "Ubuntu root filesystem already contains the Rux serial-console path {path}"
        )));
    }

    write_archive_entries(&mut cpio, &archive_entries, &mut inode)?;
    write_generated_directories(
        &mut cpio,
        &mut paths,
        &archive_entries,
        &mut inode,
        &[
            "dev",
            "proc",
            "sys",
            "dev/pts",
            "run",
            "sys/fs",
            "sys/fs/cgroup",
            "etc",
            "etc/systemd",
            "etc/systemd/system",
            "etc/systemd/system/serial-getty@ttyS0.service.d",
            "etc/systemd/system/getty.target.wants",
            "etc/systemd/system/multi-user.target.wants",
            "etc/profile.d",
        ],
    )?;

    for (path, target) in [
        ("bin", "usr/bin"),
        ("sbin", "usr/sbin"),
        ("lib", "usr/lib"),
        ("lib64", "usr/lib64"),
        ("usr/bin/sh", "dash"),
        ("usr/sbin/init", "../lib/systemd/systemd"),
    ] {
        write_generated_symlink(&mut cpio, &mut paths, path, target, &mut inode)?;
    }

    for (name, major, minor) in [("dev/console", 5, 1), ("dev/null", 1, 3)] {
        write_generated_entry(
            &mut cpio,
            name,
            &[],
            CpioMetadata {
                mode: 0o020600,
                uid: 0,
                gid: 0,
                mtime: 0,
                rdev_major: major,
                rdev_minor: minor,
            },
            inode,
        )?;
        inode = inode.checked_add(1).ok_or_else(|| {
            InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
        })?;
    }

    write_generated_entry(
        &mut cpio,
        "init",
        INIT_SCRIPT,
        CpioMetadata {
            mode: 0o100755,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "etc/systemd/system/rux-guest-ready.service",
        READY_SERVICE,
        CpioMetadata {
            mode: 0o100644,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "etc/systemd/system/serial-getty@ttyS0.service.d/override.conf",
        SERIAL_GETTY_OVERRIDE,
        CpioMetadata {
            mode: 0o100644,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "etc/systemd/system/getty.target.wants/serial-getty@ttyS0.service",
        b"/usr/lib/systemd/system/serial-getty@.service",
        CpioMetadata {
            mode: 0o120777,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "etc/systemd/system/multi-user.target.wants/rux-guest-ready.service",
        b"/etc/systemd/system/rux-guest-ready.service",
        CpioMetadata {
            mode: 0o120777,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "etc/systemd/system/rux-serial-console.service",
        SERIAL_CONSOLE_SERVICE,
        CpioMetadata {
            mode: 0o100644,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "etc/systemd/system/multi-user.target.wants/rux-serial-console.service",
        b"/etc/systemd/system/rux-serial-console.service",
        CpioMetadata {
            mode: 0o120777,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "etc/profile.d/rux-guest-ready.sh",
        SHELL_READY_PROFILE,
        CpioMetadata {
            mode: 0o100644,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    write_generated_entry(
        &mut cpio,
        "TRAILER!!!",
        &[],
        CpioMetadata {
            mode: 0,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        inode,
    )?;
    cpio.finish()?.sync_all()?;
    Ok(version)
}

fn should_prune_path(path: &str, is_directory: bool, profile: InitramfsProfile) -> bool {
    if profile == InitramfsProfile::Standard {
        return false;
    }

    // Keep each top-level directory so packages can recreate its contents.
    const PRUNED_TREES: &[&str] = &[
        "usr/share/doc",
        "usr/share/man",
        "usr/share/info",
        "usr/lib/udev/hwdb.d",
        "var/cache/apt/archives",
    ];
    if PRUNED_TREES.iter().any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|remainder| remainder.starts_with('/'))
    }) {
        return true;
    }
    if !is_directory
        && matches!(
            path,
            "usr/lib/udev/hwdb.bin"
                | "var/cache/apt/pkgcache.bin"
                | "var/cache/apt/srcpkgcache.bin"
        )
    {
        return true;
    }
    false
}

fn validate_ubuntu_rootfs(
    paths: &HashSet<String>,
    os_release: Option<&[u8]>,
) -> Result<String, InitramfsError> {
    for path in [
        "etc/os-release",
        "usr/lib/os-release",
        "usr/lib/systemd/systemd",
        "usr/lib/systemd/system/serial-getty@.service",
        "usr/bin/bash",
        "usr/bin/apt-get",
        "usr/bin/dpkg",
        "usr/bin/gpgv",
        "usr/bin/dash",
        "usr/bin/grep",
        "usr/bin/mkdir",
        "usr/bin/mount",
        "usr/bin/stty",
        "usr/sbin/agetty",
    ] {
        if !paths.contains(path) {
            return Err(InitramfsError::Archive(format!(
                "Ubuntu root filesystem is missing required path {path}"
            )));
        }
    }

    let os_release = std::str::from_utf8(os_release.ok_or_else(|| {
        InitramfsError::Archive("Ubuntu root filesystem has no /usr/lib/os-release".to_owned())
    })?)
    .map_err(|error| InitramfsError::Archive(format!("invalid os-release: {error}")))?;
    let fields = os_release
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect::<HashMap<_, _>>();
    if fields.get("ID").copied() != Some("ubuntu") {
        return Err(InitramfsError::Archive(
            "root filesystem os-release does not identify Ubuntu".to_owned(),
        ));
    }
    let version = fields
        .get("VERSION_ID")
        .copied()
        .map(|value| value.trim_matches('"'))
        .ok_or_else(|| InitramfsError::Archive("Ubuntu os-release has no VERSION_ID".to_owned()))?;
    if !supported_ubuntu_release(version) {
        return Err(InitramfsError::Archive(format!(
            "Ubuntu root filesystem version {version} is not a supported year.month release"
        )));
    }
    Ok(version.to_owned())
}

fn supported_ubuntu_release(version: &str) -> bool {
    let mut parts = version.split('.');
    let Some(year) = parts.next().and_then(|part| part.parse::<u32>().ok()) else {
        return false;
    };
    let Some(month) = parts.next() else {
        return false;
    };
    year >= 20 && matches!(month, "04" | "10") && parts.next().is_none()
}

fn write_archive_entries(
    writer: &mut impl Write,
    entries: &[ArchiveEntry],
    next_inode: &mut u32,
) -> Result<(), InitramfsError> {
    let paths = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.path.as_str(), index))
        .collect::<HashMap<_, _>>();
    let mut roots = Vec::with_capacity(entries.len());
    for index in 0..entries.len() {
        let mut visited = HashSet::new();
        roots.push(resolve_hard_link(index, entries, &paths, &mut visited)?);
    }

    let mut groups = HashMap::<usize, Vec<usize>>::new();
    for (index, root) in roots.into_iter().enumerate() {
        groups.entry(root).or_default().push(index);
    }
    let mut emitted = HashSet::new();
    for index in 0..entries.len() {
        let root = resolve_hard_link(index, entries, &paths, &mut HashSet::new())?;
        if !emitted.insert(root) {
            continue;
        }
        let group = &groups[&root];
        let link_count = u32::try_from(group.len()).map_err(|_| {
            InitramfsError::Archive("hard-link group exceeds the newc link count limit".to_owned())
        })?;
        // Linux init/initramfs.c creates the inode and writes file data on the first
        // entry in a hard-link group, then skips data for subsequent links.
        let data_index = *group.first().expect("hard-link groups are nonempty");
        let inode = *next_inode;
        *next_inode = next_inode.checked_add(1).ok_or_else(|| {
            InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
        })?;
        for member in group {
            let data: &[u8] = if *member == data_index {
                &entries[root].data
            } else {
                &[]
            };
            write_newc(
                writer,
                &entries[*member].path,
                data,
                entries[root].metadata,
                inode,
                link_count,
            )?;
        }
    }
    Ok(())
}

fn resolve_hard_link(
    index: usize,
    entries: &[ArchiveEntry],
    paths: &HashMap<&str, usize>,
    visited: &mut HashSet<usize>,
) -> Result<usize, InitramfsError> {
    let Some(target) = entries[index].hard_link.as_deref() else {
        return Ok(index);
    };
    if !visited.insert(index) {
        return Err(InitramfsError::Archive(format!(
            "hard-link cycle detected at {}",
            entries[index].path
        )));
    }
    let target_index = paths.get(target).copied().ok_or_else(|| {
        InitramfsError::Archive(format!(
            "hard-link target {target} for {} is missing",
            entries[index].path
        ))
    })?;
    let root = resolve_hard_link(target_index, entries, paths, visited)?;
    if entries[root].metadata.mode & 0o170000 != 0o100000 {
        return Err(InitramfsError::Archive(format!(
            "hard-link target {target} is not a regular file"
        )));
    }
    Ok(root)
}

fn write_generated_entry(
    writer: &mut impl Write,
    name: &str,
    data: &[u8],
    metadata: CpioMetadata,
    inode: u32,
) -> Result<(), InitramfsError> {
    write_newc(writer, name, data, metadata, inode, 1)
}

fn write_generated_directories(
    writer: &mut impl Write,
    paths: &mut HashSet<String>,
    entries: &[ArchiveEntry],
    next_inode: &mut u32,
    directories: &[&str],
) -> Result<(), InitramfsError> {
    for directory in directories {
        if paths.contains(*directory) {
            let is_directory = entries
                .iter()
                .find(|entry| entry.path == *directory)
                .ok_or_else(|| {
                    InitramfsError::Archive(format!(
                        "missing metadata for existing root filesystem path {directory}"
                    ))
                })?
                .metadata
                .mode
                & 0o170000
                == 0o040000;
            if !is_directory {
                return Err(InitramfsError::Archive(format!(
                    "Ubuntu root filesystem path {directory} is not a directory"
                )));
            }
            continue;
        }
        write_generated_entry(
            writer,
            directory,
            &[],
            CpioMetadata {
                mode: 0o040755,
                uid: 0,
                gid: 0,
                mtime: 0,
                rdev_major: 0,
                rdev_minor: 0,
            },
            *next_inode,
        )?;
        paths.insert((*directory).to_owned());
        *next_inode = next_inode.checked_add(1).ok_or_else(|| {
            InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
        })?;
    }
    Ok(())
}

fn write_generated_symlink(
    writer: &mut impl Write,
    paths: &mut HashSet<String>,
    path: &str,
    target: &str,
    inode: &mut u32,
) -> Result<(), InitramfsError> {
    if paths.contains(path) {
        return Ok(());
    }
    write_generated_entry(
        writer,
        path,
        target.as_bytes(),
        CpioMetadata {
            mode: 0o120777,
            uid: 0,
            gid: 0,
            mtime: 0,
            rdev_major: 0,
            rdev_minor: 0,
        },
        *inode,
    )?;
    paths.insert(path.to_owned());
    *inode = inode.checked_add(1).ok_or_else(|| {
        InitramfsError::Archive("too many entries for newc inode numbering".to_owned())
    })?;
    Ok(())
}

fn read_limited(
    reader: &mut impl Read,
    expected_size: u64,
    data: &mut Vec<u8>,
    total_size: &mut u64,
) -> Result<(), InitramfsError> {
    if expected_size > MAX_CPIO_FILE_SIZE {
        return Err(InitramfsError::Archive(
            "root filesystem file exceeds the newc format size limit".to_owned(),
        ));
    }
    *total_size = total_size
        .checked_add(expected_size)
        .ok_or_else(|| InitramfsError::Archive("root filesystem size overflow".to_owned()))?;
    if *total_size > MAX_FILE_SIZE {
        return Err(InitramfsError::Archive(format!(
            "root filesystem exceeds the {MAX_FILE_SIZE}-byte extraction limit"
        )));
    }

    let capacity = usize::try_from(expected_size)
        .map_err(|_| InitramfsError::Archive("file size does not fit memory limits".to_owned()))?;
    data.reserve(capacity);
    reader.take(expected_size + 1).read_to_end(data)?;
    if data.len() as u64 != expected_size {
        return Err(InitramfsError::Archive(
            "archive entry size does not match its header".to_owned(),
        ));
    }
    Ok(())
}

fn discard_limited(
    reader: &mut impl Read,
    expected_size: u64,
    total_size: &mut u64,
) -> Result<(), InitramfsError> {
    if expected_size > MAX_CPIO_FILE_SIZE {
        return Err(InitramfsError::Archive(
            "root filesystem file exceeds the newc format size limit".to_owned(),
        ));
    }
    *total_size = total_size
        .checked_add(expected_size)
        .ok_or_else(|| InitramfsError::Archive("root filesystem size overflow".into()))?;
    if *total_size > MAX_FILE_SIZE {
        return Err(InitramfsError::Archive(format!(
            "root filesystem exceeds the {MAX_FILE_SIZE}-byte extraction limit"
        )));
    }

    let mut limited = reader.take(expected_size + 1);
    let actual_size = io::copy(&mut limited, &mut io::sink())?;
    if actual_size != expected_size {
        return Err(InitramfsError::Archive(
            "archive entry size does not match its header".to_owned(),
        ));
    }
    Ok(())
}

fn normalize_archive_path(path: &Path) -> Result<Option<String>, InitramfsError> {
    if path.is_absolute() {
        return Err(InitramfsError::Archive(format!(
            "absolute paths are not allowed: {}",
            path.display()
        )));
    }

    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => {
                let part = part.to_str().ok_or_else(|| {
                    InitramfsError::Archive(format!(
                        "root filesystem path is not UTF-8: {}",
                        path.display()
                    ))
                })?;
                if part.contains('\\') || part.as_bytes().contains(&0) {
                    return Err(InitramfsError::Archive(format!(
                        "invalid root filesystem path: {}",
                        path.display()
                    )));
                }
                parts.push(part);
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(InitramfsError::Archive(format!(
                    "path traversal is not allowed: {}",
                    path.display()
                )));
            }
        }
    }

    if parts.is_empty() {
        return Ok(None);
    }
    let normalized = parts.join("/");
    if normalized.len() > MAX_PATH_SIZE {
        return Err(InitramfsError::Archive(
            "root filesystem path exceeds the newc format limit".to_owned(),
        ));
    }
    Ok(Some(normalized))
}

fn device_numbers<R: Read>(
    entry: &tar::Entry<'_, R>,
    _path: &str,
) -> Result<(u32, u32), InitramfsError> {
    let major = entry
        .header()
        .device_major()
        .map_err(|error| InitramfsError::Archive(error.to_string()))?
        .unwrap_or(0);
    let minor = entry
        .header()
        .device_minor()
        .map_err(|error| InitramfsError::Archive(error.to_string()))?
        .unwrap_or(0);
    Ok((major, minor))
}

fn header_u32(value: io::Result<u64>, field: &str, path: &str) -> Result<u32, InitramfsError> {
    let value = value.map_err(|error| InitramfsError::Archive(error.to_string()))?;
    u32::try_from(value)
        .map_err(|_| InitramfsError::Archive(format!("{field} is out of range for {path}")))
}

fn write_newc(
    writer: &mut impl Write,
    name: &str,
    data: &[u8],
    metadata: CpioMetadata,
    inode: u32,
    link_count: u32,
) -> Result<(), InitramfsError> {
    let name_size = name.len() + 1;
    let file_size = u32::try_from(data.len())
        .map_err(|_| InitramfsError::Archive(format!("initramfs entry is too large: {name}")))?;
    let name_size = u32::try_from(name_size)
        .map_err(|_| InitramfsError::Archive(format!("initramfs path is too long: {name}")))?;
    writer.write_all(b"070701")?;
    for field in [
        inode,
        metadata.mode,
        metadata.uid,
        metadata.gid,
        link_count,
        metadata.mtime,
        file_size,
        0,
        0,
        metadata.rdev_major,
        metadata.rdev_minor,
        name_size,
        0,
    ] {
        write!(writer, "{field:08x}")?;
    }
    writer.write_all(name.as_bytes())?;
    writer.write_all(&[0])?;
    write_padding(writer, 110 + name_size as usize)?;
    writer.write_all(data)?;
    write_padding(writer, data.len())?;
    Ok(())
}

fn write_padding(writer: &mut impl Write, length: usize) -> io::Result<()> {
    let padding = (4 - (length % 4)) % 4;
    writer.write_all(&[0; 3][..padding])
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{read::GzDecoder, write::GzEncoder};
    use std::{
        io::{Cursor, Read, Write},
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };
    use tar::{Builder, Header};

    fn temp_path(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        std::env::temp_dir().join(format!("rux-{label}-{}-{nonce}", std::process::id()))
    }

    fn append_file(builder: &mut Builder<GzEncoder<Vec<u8>>>, path: &str, data: &[u8]) {
        let mut header = Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_cksum();
        builder
            .append_data(&mut header, path, Cursor::new(data))
            .expect("append tar entry");
    }

    fn append_symlink(builder: &mut Builder<GzEncoder<Vec<u8>>>, path: &str, target: &str) {
        let mut header = Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_link_name(target).expect("set symlink target");
        header.set_cksum();
        builder
            .append_data(&mut header, path, io::empty())
            .expect("append symlink");
    }

    fn append_hardlink(builder: &mut Builder<GzEncoder<Vec<u8>>>, path: &str, target: &str) {
        let mut header = Header::new_gnu();
        header.set_entry_type(tar::EntryType::Link);
        header.set_size(0);
        header.set_mode(0o755);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_link_name(target).expect("set hardlink target");
        header.set_cksum();
        builder
            .append_data(&mut header, path, io::empty())
            .expect("append hardlink");
    }

    fn append_ubuntu_fixture(builder: &mut Builder<GzEncoder<Vec<u8>>>) {
        append_ubuntu_fixture_version(builder, "24.04");
    }

    fn append_ubuntu_fixture_version(builder: &mut Builder<GzEncoder<Vec<u8>>>, version: &str) {
        let os_release = format!("ID=ubuntu\nVERSION_ID=\"{version}\"\n");
        append_file(builder, "usr/lib/os-release", os_release.as_bytes());
        append_symlink(builder, "etc/os-release", "../usr/lib/os-release");
        append_file(builder, "usr/lib/systemd/systemd", b"systemd");
        append_file(
            builder,
            "usr/lib/systemd/system/serial-getty@.service",
            b"serial getty unit",
        );
        append_file(builder, "usr/bin/bash", b"bash");
        append_file(builder, "usr/bin/apt-get", b"apt");
        append_file(builder, "usr/bin/dpkg", b"dpkg");
        append_file(builder, "usr/bin/gpgv", b"gpgv");
        append_file(builder, "usr/bin/dash", b"dash");
        append_file(builder, "usr/bin/grep", b"grep");
        append_file(builder, "usr/bin/mkdir", b"mkdir");
        append_file(builder, "usr/bin/mount", b"mount");
        append_file(builder, "usr/bin/stty", b"stty");
        append_file(builder, "usr/sbin/agetty", b"agetty");
    }

    fn cpio_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>, u32, u32, u32)> {
        let mut decoder = GzDecoder::new(bytes);
        let mut archive = Vec::new();
        decoder.read_to_end(&mut archive).expect("decompress cpio");
        let mut offset = 0usize;
        let mut entries = Vec::new();
        loop {
            assert_eq!(&archive[offset..offset + 6], b"070701");
            let number = |start: usize| {
                u32::from_str_radix(
                    std::str::from_utf8(&archive[start..start + 8]).expect("hex field"),
                    16,
                )
                .expect("numeric field")
            };
            let mode = number(offset + 14);
            let inode = number(offset + 6);
            let file_size = number(offset + 54) as usize;
            let link_count = number(offset + 38);
            let name_size = number(offset + 94) as usize;
            let name_start = offset + 110;
            let name_end = name_start + name_size;
            let name = std::str::from_utf8(&archive[name_start..name_end - 1])
                .expect("entry name")
                .to_owned();
            let data_start = (name_end + 3) & !3;
            let data_end = data_start + file_size;
            let data = archive[data_start..data_end].to_vec();
            if name == "TRAILER!!!" {
                break;
            }
            entries.push((name, data, mode, inode, link_count));
            offset = (data_end + 3) & !3;
        }
        entries
    }

    #[test]
    fn accepts_ubuntu_2704_without_relaxing_release_format_checks() {
        assert!(supported_ubuntu_release("27.04"));
        assert!(supported_ubuntu_release("26.10"));
        assert!(supported_ubuntu_release("24.04"));
        assert!(!supported_ubuntu_release("27.05"));
        assert!(!supported_ubuntu_release("27.04.1"));
        assert!(!supported_ubuntu_release("tenacious"));
    }

    #[test]
    fn init_script_creates_and_checks_mount_directories_in_order() {
        let script = std::str::from_utf8(INIT_SCRIPT).expect("init script utf-8");
        let proc_mount = script.find("mount -t proc proc /proc").expect("proc mount");
        let sys_mount = script
            .find("mount -t sysfs sysfs /sys")
            .expect("sysfs mount");
        let devtmpfs_mount = script
            .find("mount -t devtmpfs devtmpfs /dev")
            .expect("devtmpfs mount");
        let pts_creation = script
            .find("ensure_dir /dev/pts")
            .expect("devpts mountpoint creation");
        let pts_validation = script
            .find("[ ! -d /dev/pts ]")
            .expect("devpts mountpoint validation");
        let devpts_mount = script
            .find("mount -t devpts devpts /dev/pts")
            .expect("devpts mount");

        assert!(proc_mount < sys_mount);
        assert!(sys_mount < devtmpfs_mount);
        assert!(devtmpfs_mount < pts_creation);
        assert!(pts_creation < pts_validation);
        assert!(pts_validation < devpts_mount);
        for directory in [
            "/proc",
            "/sys",
            "/dev",
            "/run",
            "/dev/pts",
            "/sys/fs/cgroup",
        ] {
            assert!(script.contains(&format!("ensure_dir {directory}")));
        }
        assert!(script.starts_with("#!/bin/sh\nset -eux\n"));
        assert!(script.ends_with("exec /usr/lib/systemd/systemd\n"));
    }

    #[test]
    fn init_script_mounts_only_an_explicit_preformatted_ext4_data_disk() {
        let script = std::str::from_utf8(INIT_SCRIPT).expect("init script utf-8");
        let parse_cmdline = script.find("for argument in $(cat /proc/cmdline)").unwrap();
        let validate_device = script.find("case \"$data_disk\" in").unwrap();
        let mount_disk = script
            .find("mount -t ext4 -o noatime \"$data_disk\" /mnt/rux-data")
            .unwrap();
        let start_systemd = script.find("exec /usr/lib/systemd/systemd").unwrap();

        assert!(parse_cmdline < validate_device);
        assert!(validate_device < mount_disk);
        assert!(mount_disk < start_systemd);
        assert!(script.contains("rux.data_disk=*) data_disk=${argument#rux.data_disk=}"));
        assert!(script.contains("/dev/sd[a-z]"));
        assert!(script.contains("configured data disk device is missing"));
        assert!(script.contains("cannot mount preformatted ext4 data disk"));
        assert!(!script.contains("mkfs."));
    }

    #[test]
    fn low_memory_profile_prunes_only_documentation_caches_and_udev_database() {
        for path in [
            "usr/share/doc/bash/changelog.gz",
            "usr/share/man/man1/bash.1.gz",
            "usr/share/info/bash.info.gz",
            "usr/lib/udev/hwdb.d/20-pci-vendor-model.hwdb",
            "var/cache/apt/archives/package.deb",
            "usr/lib/udev/hwdb.bin",
            "var/cache/apt/pkgcache.bin",
            "var/cache/apt/srcpkgcache.bin",
        ] {
            assert!(should_prune_path(path, false, InitramfsProfile::LowMemory));
            assert!(!should_prune_path(path, false, InitramfsProfile::Standard));
        }

        for path in [
            "usr/lib/systemd/systemd",
            "usr/bin/bash",
            "usr/bin/apt-get",
            "usr/bin/dpkg",
            "usr/bin/gpgv",
            "usr/bin/grep",
            "usr/bin/mount",
            "etc/os-release",
            "var/lib/dpkg/status",
        ] {
            assert!(!should_prune_path(path, false, InitramfsProfile::LowMemory));
        }

        assert!(!should_prune_path(
            "usr/share/doc",
            true,
            InitramfsProfile::LowMemory
        ));
    }

    #[test]
    fn init_script_reports_directory_and_mount_failures_without_ignoring_them() {
        let script = std::str::from_utf8(INIT_SCRIPT).expect("init script utf-8");
        assert!(script.contains("RUX: mkdir failed for %s"));
        assert!(script.contains("RUX: expected directory is missing after mkdir: %s"));
        assert!(script.contains("RUX: initramfs setup failed: %s"));
        assert!(script.contains("fail 'cannot mount devpts on validated /dev/pts'"));
        assert!(!script.contains("mount -t devpts devpts /dev/pts || true"));
    }

    #[test]
    fn builds_ubuntu_systemd_initramfs_from_a_verified_archive() {
        let rootfs_path = temp_path("rootfs.tar.gz");
        let initramfs_path = temp_path("initramfs.cpio.gz");
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        append_ubuntu_fixture_version(&mut builder, "27.04");
        append_file(&mut builder, "etc/machine-id", b"staged-machine-id");
        builder.finish().expect("finish tar");
        let bytes = builder
            .into_inner()
            .expect("tar encoder")
            .finish()
            .expect("gzip rootfs");
        fs::write(&rootfs_path, bytes).expect("write rootfs fixture");

        let checksum = checksum(&rootfs_path).expect("rootfs checksum");
        let info = build_ubuntu_initramfs(&rootfs_path, &checksum, &initramfs_path)
            .expect("build Ubuntu initramfs");
        assert_eq!(info.version, "27.04");
        assert_eq!(info.sha256, checksum);
        let entries = cpio_entries(&fs::read(&initramfs_path).expect("read initramfs"));

        assert!(entries.iter().any(|(name, data, ..)| {
            name == "usr/lib/os-release" && data == b"ID=ubuntu\nVERSION_ID=\"27.04\"\n"
        }));
        assert!(entries
            .iter()
            .any(|(name, data, ..)| name == "etc/machine-id" && data.is_empty()));
        assert!(entries.iter().any(|(name, data, mode, ..)| {
            name == "init"
                && mode & 0o777 == 0o755
                && data
                    .windows(b"/usr/lib/systemd/systemd".len())
                    .any(|window| window == b"/usr/lib/systemd/systemd")
                && data
                    .windows(b"cgroup2 mount unavailable".len())
                    .any(|window| window == b"cgroup2 mount unavailable")
        }));
        for (path, target) in [
            ("bin", b"usr/bin".as_slice()),
            ("sbin", b"usr/sbin".as_slice()),
            ("lib", b"usr/lib".as_slice()),
            ("lib64", b"usr/lib64".as_slice()),
            ("usr/bin/sh", b"dash".as_slice()),
            ("usr/sbin/init", b"../lib/systemd/systemd".as_slice()),
        ] {
            assert!(entries.iter().any(|(name, data, mode, ..)| {
                name == path && data == target && mode & 0o170000 == 0o120000
            }));
        }
        assert!(entries
            .iter()
            .any(|(name, _, mode, ..)| name == "dev/console" && mode & 0o170000 == 0o020000));
        for directory in ["dev", "dev/pts", "proc", "sys", "run", "sys/fs/cgroup"] {
            assert!(entries
                .iter()
                .any(|(name, _, mode, ..)| { name == directory && mode & 0o170000 == 0o040000 }));
        }
        assert!(entries.iter().any(|(name, data, ..)| name
            == "etc/systemd/system/rux-guest-ready.service"
            && data
                .windows(b"__RUX_GUEST_INIT_READY__".len())
                .any(|window| window == b"__RUX_GUEST_INIT_READY__")));
        assert!(entries.iter().any(
            |(name, data, ..)| name == "etc/profile.d/rux-guest-ready.sh"
                && data
                    .windows(b"__RUX_GUEST_READY__".len())
                    .any(|window| window == b"__RUX_GUEST_READY__")
        ));
        fs::remove_file(rootfs_path).expect("remove rootfs fixture");
        fs::remove_file(initramfs_path).expect("remove initramfs fixture");
    }

    #[test]
    fn low_memory_profile_keeps_boot_runtime_and_omits_pruned_payload() {
        let rootfs_path = temp_path("low-memory-rootfs.tar.gz");
        let initramfs_path = temp_path("low-memory-initramfs.cpio.gz");
        let repeated_initramfs_path = temp_path("low-memory-repeat.cpio.gz");
        let standard_initramfs_path = temp_path("standard-profile.cpio.gz");
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        append_ubuntu_fixture(&mut builder);
        for path in [
            "usr/share/doc/bash/changelog.gz",
            "usr/share/man/man1/bash.1.gz",
            "usr/share/info/bash.info.gz",
            "usr/lib/udev/hwdb.d/20-pci-vendor-model.hwdb",
            "var/cache/apt/archives/package.deb",
            "usr/lib/udev/hwdb.bin",
            "var/cache/apt/pkgcache.bin",
            "var/cache/apt/srcpkgcache.bin",
        ] {
            append_file(&mut builder, path, b"optional payload");
        }
        builder.finish().expect("finish tar");
        let bytes = builder
            .into_inner()
            .expect("tar encoder")
            .finish()
            .expect("gzip rootfs");
        fs::write(&rootfs_path, bytes).expect("write rootfs fixture");

        let rootfs_checksum = checksum(&rootfs_path).expect("rootfs checksum");
        build_ubuntu_initramfs_with_profile(
            &rootfs_path,
            &rootfs_checksum,
            &initramfs_path,
            InitramfsProfile::LowMemory,
        )
        .expect("build low-memory Ubuntu initramfs");
        let artifact = inspect_initramfs(&initramfs_path).expect("inspect generated initramfs");
        assert_eq!(
            artifact.compressed_size_bytes,
            fs::metadata(&initramfs_path)
                .expect("initramfs metadata")
                .len()
        );
        assert_eq!(
            artifact.sha256,
            checksum(&initramfs_path).expect("initramfs checksum")
        );
        assert!(artifact.uncompressed_size_bytes > 0);

        build_ubuntu_initramfs_with_profile(
            &rootfs_path,
            &rootfs_checksum,
            &repeated_initramfs_path,
            InitramfsProfile::LowMemory,
        )
        .expect("repeat low-memory build");
        let repeated_artifact =
            inspect_initramfs(&repeated_initramfs_path).expect("inspect repeated build");
        assert_eq!(artifact.sha256, repeated_artifact.sha256);

        build_ubuntu_initramfs(&rootfs_path, &rootfs_checksum, &standard_initramfs_path)
            .expect("build standard profile");
        let standard_artifact =
            inspect_initramfs(&standard_initramfs_path).expect("inspect standard profile");
        assert_ne!(artifact.sha256, standard_artifact.sha256);
        assert!(artifact.uncompressed_size_bytes < standard_artifact.uncompressed_size_bytes);

        let entries = cpio_entries(&fs::read(&initramfs_path).expect("read initramfs"));
        for path in [
            "usr/lib/systemd/systemd",
            "usr/bin/bash",
            "usr/bin/apt-get",
            "usr/bin/dpkg",
            "usr/bin/gpgv",
            "usr/bin/grep",
            "usr/bin/mount",
        ] {
            assert!(
                entries.iter().any(|(name, ..)| name == path),
                "missing {path}"
            );
        }
        for path in [
            "usr/share/doc/bash/changelog.gz",
            "usr/share/man/man1/bash.1.gz",
            "usr/share/info/bash.info.gz",
            "usr/lib/udev/hwdb.d/20-pci-vendor-model.hwdb",
            "var/cache/apt/archives/package.deb",
            "usr/lib/udev/hwdb.bin",
            "var/cache/apt/pkgcache.bin",
            "var/cache/apt/srcpkgcache.bin",
        ] {
            assert!(
                !entries.iter().any(|(name, ..)| name == path),
                "kept {path}"
            );
        }
        assert!(entries.iter().any(|(name, _, mode, ..)| {
            name == "init" && mode & 0o170000 == 0o100000 && mode & 0o777 == 0o755
        }));

        fs::remove_file(rootfs_path).expect("remove rootfs fixture");
        fs::remove_file(initramfs_path).expect("remove initramfs fixture");
        fs::remove_file(repeated_initramfs_path).expect("remove repeated initramfs fixture");
        fs::remove_file(standard_initramfs_path).expect("remove standard initramfs fixture");
    }

    #[test]
    fn rejects_archive_entry_that_conflicts_with_cpio_trailer() {
        let rootfs_path = temp_path("rootfs-trailer.tar.gz");
        let initramfs_path = temp_path("initramfs-trailer.cpio.gz");
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        append_ubuntu_fixture(&mut builder);
        append_file(&mut builder, "TRAILER!!!", b"unexpected archive entry");
        builder.finish().expect("finish tar");
        let bytes = builder
            .into_inner()
            .expect("tar encoder")
            .finish()
            .expect("gzip rootfs");
        fs::write(&rootfs_path, bytes).expect("write rootfs fixture");

        let checksum = checksum(&rootfs_path).expect("rootfs checksum");
        let error = build_ubuntu_initramfs(&rootfs_path, &checksum, &initramfs_path)
            .expect_err("reject CPIO trailer collision");
        assert!(error.to_string().contains("TRAILER!!!"));
        assert!(!initramfs_path.exists());

        fs::remove_file(rootfs_path).expect("remove rootfs fixture");
    }

    #[test]
    fn preserves_ubuntu_hard_links_in_newc_metadata() {
        let rootfs_path = temp_path("hardlink-rootfs.tar.gz");
        let initramfs_path = temp_path("hardlink-initramfs.cpio.gz");
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        append_ubuntu_fixture(&mut builder);
        append_hardlink(
            &mut builder,
            "usr/bin/shared-tool-copy",
            "usr/bin/shared-tool",
        );
        append_file(&mut builder, "usr/bin/shared-tool", b"same inode data");
        builder.finish().expect("finish tar");
        let bytes = builder
            .into_inner()
            .expect("tar encoder")
            .finish()
            .expect("gzip rootfs");
        fs::write(&rootfs_path, bytes).expect("write rootfs fixture");

        let checksum = checksum(&rootfs_path).expect("rootfs checksum");
        build_ubuntu_initramfs(&rootfs_path, &checksum, &initramfs_path)
            .expect("build hardlink initramfs");
        let entries = cpio_entries(&fs::read(&initramfs_path).expect("read initramfs"));
        let original = entries
            .iter()
            .find(|entry| entry.0 == "usr/bin/shared-tool")
            .expect("original hardlink");
        let alias = entries
            .iter()
            .find(|entry| entry.0 == "usr/bin/shared-tool-copy")
            .expect("hardlink alias");
        assert_eq!(original.3, alias.3);
        assert_eq!(original.4, 2);
        assert_eq!(alias.4, 2);
        assert_eq!(original.1.len() + alias.1.len(), b"same inode data".len());
        let first_idx = entries
            .iter()
            .position(|entry| entry.3 == original.3)
            .expect("first hardlink entry");
        let second_idx = entries
            .iter()
            .rposition(|entry| entry.3 == original.3)
            .expect("second hardlink entry");
        assert!(first_idx < second_idx);
        assert_eq!(entries[first_idx].1, b"same inode data");
        assert!(entries[second_idx].1.is_empty());
        fs::remove_file(rootfs_path).expect("remove fixture");
        fs::remove_file(initramfs_path).expect("remove fixture");
    }

    #[test]
    fn rejects_non_ubuntu_rootfs_and_bad_checksum_without_output() {
        let rootfs_path = temp_path("non-ubuntu-rootfs.tar.gz");
        let initramfs_path = temp_path("non-ubuntu-initramfs.cpio.gz");
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        append_file(
            &mut builder,
            "usr/lib/os-release",
            b"ID=alpine\nVERSION_ID=\"3.22\"\n",
        );
        builder.finish().expect("finish tar");
        let bytes = builder
            .into_inner()
            .expect("tar encoder")
            .finish()
            .expect("gzip rootfs");
        fs::write(&rootfs_path, bytes).expect("write rootfs fixture");
        assert!(build_ubuntu_initramfs(&rootfs_path, &"0".repeat(64), &initramfs_path).is_err());
        let checksum = checksum(&rootfs_path).expect("rootfs checksum");
        assert!(build_ubuntu_initramfs(&rootfs_path, &checksum, &initramfs_path).is_err());
        assert!(!initramfs_path.exists());
        fs::remove_file(rootfs_path).expect("remove fixture");
    }

    #[test]
    fn rejects_rootfs_path_traversal_without_leaving_partial_output() {
        let rootfs_path = temp_path("bad-rootfs.tar.gz");
        let initramfs_path = temp_path("bad-initramfs.cpio.gz");
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        append_file(&mut builder, "safe.txt", b"bad");
        builder.finish().expect("finish tar");
        let compressed_tar = builder
            .into_inner()
            .expect("tar encoder")
            .finish()
            .expect("gzip rootfs");
        let mut tar_bytes = Vec::new();
        GzDecoder::new(Cursor::new(compressed_tar))
            .read_to_end(&mut tar_bytes)
            .expect("decompress tar fixture");
        tar_bytes[..8].copy_from_slice(b"../evilx");
        tar_bytes[148..156].fill(b' ');
        let tar_checksum: u64 = tar_bytes[..512].iter().map(|byte| u64::from(*byte)).sum();
        tar_bytes[148..156].copy_from_slice(format!("{tar_checksum:06o}\0 ").as_bytes());
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(&tar_bytes)
            .expect("compress malicious archive");
        let bytes = encoder.finish().expect("finish malicious archive");
        fs::write(&rootfs_path, bytes).expect("write rootfs fixture");

        let checksum = checksum(&rootfs_path).expect("rootfs checksum");
        let error = build_ubuntu_initramfs(&rootfs_path, &checksum, &initramfs_path)
            .expect_err("reject traversal");
        assert!(error.to_string().contains("path traversal"));
        assert!(!initramfs_path.exists());
        fs::remove_file(rootfs_path).expect("remove rootfs fixture");
    }

    #[test]
    fn refuses_to_overwrite_an_existing_initramfs() {
        let output = temp_path("existing-initramfs.cpio.gz");
        fs::write(&output, b"preserve").expect("write existing output");
        let missing_rootfs = temp_path("missing-rootfs.tar.gz");
        let error = build_ubuntu_initramfs(&missing_rootfs, &"0".repeat(64), &output)
            .expect_err("must not overwrite");
        assert!(matches!(error, InitramfsError::Io(_)));
        assert_eq!(
            fs::read(&output).expect("read existing output"),
            b"preserve"
        );
        fs::remove_file(output).expect("remove fixture");
    }
}
