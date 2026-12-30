#![cfg(windows)]

use std::{
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct TemporaryInitrd(PathBuf);

impl Drop for TemporaryInitrd {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn required_path(name: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set {name} to an independently verified guest artifact"))
}

#[test]
#[ignore = "requires elevated HCS access, a compatible Linux kernel, and signed/verified Ubuntu artifacts"]
fn boots_ubuntu_and_executes_real_guest_commands() {
    let kernel = required_path("RUX_LINUX_KERNEL");
    let rootfs = required_path("RUX_UBUNTU_ROOTFS");
    let checksum = std::env::var("RUX_UBUNTU_ROOTFS_SHA256")
        .expect("set RUX_UBUNTU_ROOTFS_SHA256 for the prepared rootfs archive");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock")
        .as_nanos();
    let initrd = TemporaryInitrd(
        std::env::temp_dir().join(format!("rux-ubuntu-{}-{nonce}.cpio.gz", std::process::id())),
    );

    let build = Command::new(env!("CARGO_BIN_EXE_rux"))
        .args(["kernel", "build-ubuntu-initrd", "--rootfs"])
        .arg(&rootfs)
        .arg("--sha256")
        .arg(checksum)
        .arg("--output")
        .arg(&initrd.0)
        .output()
        .expect("launch initramfs builder");
    assert!(
        build.status.success(),
        "Ubuntu initramfs build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let name = format!("rux-ubuntu-{}-{nonce}", std::process::id());
    let guest = Command::new(env!("CARGO_BIN_EXE_rux"))
        .args(["guest", "run", "--kernel"])
        .arg(kernel)
        .arg("--initrd")
        .arg(&initrd.0)
        .arg("--name")
        .arg(name)
        .args([
            "--timeout-seconds",
            "300",
            "--command",
            "echo PID1=$(cat /proc/1/comm); \
             cat /etc/os-release; uname -a; id; free -h; \
             echo CGROUP_CONTROLLERS=$(cat /sys/fs/cgroup/cgroup.controllers 2>/dev/null || echo unavailable); \
             mkdir -p /tmp/rux-fs-test && echo ok > /tmp/rux-fs-test/a && \
             ln -s /tmp/rux-fs-test/a /tmp/rux-fs-test/sym && \
             ln /tmp/rux-fs-test/a /tmp/rux-fs-test/hard && \
             test \"$(cat /tmp/rux-fs-test/sym)\" = ok && \
             test \"$(cat /tmp/rux-fs-test/hard)\" = ok && \
             rm -rf /tmp/rux-fs-test && echo FS_OK=1; \
             sh -c 'sleep 0.1 & wait $!; exit 7'; echo SUBEXIT=$?; \
             echo NET_LO=$(test -d /sys/class/net/lo && echo present || echo missing); \
             bash --version",
        ])
        .output()
        .expect("launch HCS guest");
    let stdout = String::from_utf8_lossy(&guest.stdout);
    let stderr = String::from_utf8_lossy(&guest.stderr);
    assert!(
        guest.status.success(),
        "HCS guest command failed.\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("PID1=systemd"), "guest output:\n{stdout}");
    assert!(stdout.contains("ID=ubuntu"), "guest output:\n{stdout}");
    assert!(stdout.contains("Linux"), "guest output:\n{stdout}");
    assert!(stdout.contains("FS_OK=1"), "guest output:\n{stdout}");
    assert!(stdout.contains("SUBEXIT=7"), "guest output:\n{stdout}");
    assert!(stdout.contains("GNU bash"), "guest output:\n{stdout}");
    assert!(stdout.contains("uid=0"), "guest output:\n{stdout}");
}
