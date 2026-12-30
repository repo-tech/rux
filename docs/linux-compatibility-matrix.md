# Rux Linux Compatibility Matrix

Current baseline: Ubuntu `27.04 (Tenacious T-Rex)`, kernel `7.3.0-9-generic`,
`systemd 263-1ubuntu1`, booted via Windows HCS `LinuxKernelDirect`.

| Capability | Status | Evidence / Notes |
| --- | --- | --- |
| HCS `LinuxKernelDirect` boot | Supported | Verified 2026-12-30 (`rux-ubuntu-27-04-v5`) |
| `systemd` PID 1 | Supported | `systemd 263-1ubuntu1` reached `multi-user.target` and `graphical.target` in `3.551s` |
| `procfs` (`/proc`) | Supported | Mounted in `/init` |
| `sysfs` (`/sys`) | Supported | Mounted in `/init` |
| `devtmpfs` (`/dev`) | Supported | Mounted in `/init` |
| `devpts` (`/dev/pts`) | Supported | Mounted in `/init` after `devtmpfs` and verified directory check |
| `tmpfs` (`/run`, `/tmp`) | Supported | Mounted in `/init` and by `systemd` (`tmp.mount`) |
| `cgroups v2` (`/sys/fs/cgroup`) | Supported | Mounted in `/init` (kernel `7.3.0-9-generic`) |
| Serial console (`ttyS0`) + autologin | Supported | `rux-serial-console.service` logs in `uid=0(root)` |
| Framed command execution + exit status | Supported | `uname -a; id; cat /etc/os-release` verified |
| Hard-linked `uutils` coreutils | Supported | Fixed via CPIO `newc` `group.first()` data placement |
| `udev` / `dev-*.device` units | Unsupported (current rootfs) | Minimal rootfs does not ship/run `systemd-udevd` |
| cgroup BPF features | Partially supported | `systemd` logs `Neither libbpf.so.1 nor libbpf.so.0 are installed` |
| Kernel modules (`modprobe`) | Unsupported (current rootfs) | `modprobe` binary not bundled in minimal initramfs |
| OverlayFS | Not tested | Kernel `7.3.0-9-generic` supports it; guest storage test pending |
| PID / mount / net / user namespaces | Not tested | Not yet exercised inside Rux guest |
| Linux capabilities / seccomp | Not tested | Not yet exercised inside Rux guest |
| Networking / DNS / loopback | Not tested | No virtual NIC wired in direct-boot HCS config yet |
| Persistent rootfs / VHDX | Partially supported | HCS VHDX UEFI config exists; direct-boot Ubuntu currently runs in initramfs |
| `apt` package install / upgrade | Not tested | Blocked until persistent storage + guest networking are wired |
| Docker Engine / `containerd` | Not tested | Requires persistent storage, networking, and namespace/overlay verification |
