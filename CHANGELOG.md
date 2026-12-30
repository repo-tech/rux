# Changelog

## [0.3.0] - 2026-12-27

### Added

- Repository, architecture, roadmap, and blocker audit for Phase 3.
- HCS backend capability and required-export probing.
- Kernel artifact metadata and SHA-256 verification.
- Alpine, Debian, and Ubuntu distribution catalog entries.
- Safe local distribution image path validation.
- Versioned public API and OxenDock integration contract types.
- `rux distro list`, `rux kernel verify`, and `rux api info` CLI diagnostics.

### Blocked

- Real Linux kernel boot remains blocked until an elevated/virtualization-enabled
  Windows runner and verified kernel/root filesystem artifacts are available.
- Docker Engine workloads require a real guest and are not implemented or mocked.

## [0.2.0] - 2026-12-27

### Added

- Portable `HypervisorBackend` abstraction with typed VM configuration and lifecycle errors.
- Deterministic mock hypervisor backend with lifecycle and resource-limit tests.
- Windows Hypervisor Platform discovery and partial partition workflow.
- `rux backend list` and `rux backend info` diagnostics.
- Linux-portable and Windows CI jobs.
- Windows setup and Phase 2 benchmark documentation.

### Changed

- Updated the project status from Phase 1 foundation to Phase 2 virtualization foundation.

### Known limitations

- Virtual processors, kernel loading, Linux guest boot, and guest networking are not implemented.
- Real WHP partition integration requires an elevated, virtualization-enabled Windows runner.

## Unreleased

### Added

- Verified persistent `--keep-alive` guest lifecycle on elevated Windows HCS:
  `rux guest list`, sequential `rux guest exec` reusing the same `boot_id`
  (`da93114c-1bbb-496d-96c5-40d5e51b4a37`) and `machine_id`, guest `free -h`
  (`386Mi` total, `220Mi` used, `165Mi` available), `df -h` (pseudo-fs only),
  and `rux guest stop` (`shutdown_mode=guest-graceful`).
- Verified 10/10 consecutive Ubuntu 27.04 HCS boots (`512 MiB`, `systemd`
  PID 1, tmpfs/symlink/hard-link checks, child exit code `7`; median ready
  `8138.5 ms`, median forced shutdown `128 ms`).
- Verified end-to-end Ubuntu 27.04 (`Tenacious T-Rex`) HCS `LinuxKernelDirect`
  boot to `systemd 263-1ubuntu1` PID 1 (`3.551s`), serial autologin, and framed
  command execution (`uname -a; id; cat /etc/os-release`).
- Fixed CPIO `newc` hard-link data placement (`group.first()`) for Linux
  `init/initramfs.c` so Ubuntu 27.04 `uutils` coreutils hard links unpack with
  real file data.
- Added `rux-serial-console.service` under `multi-user.target.wants/` without a
  udev `BindsTo=dev-ttyS0.device` dependency.
- Initramfs directory validation and explicit `/dev/pts` creation diagnostics
  before mounting devpts; guest serial failures retain the complete log in a
  temp file and show the final 8 KiB in the error.
- Configurable HCS create/start/stop timeouts; `rux guest run` now defaults to
  1 CPU, 512 MiB, a 120 second startup deadline, and a 15 second shutdown
  deadline (guest memory range 512 MiB–2 GiB).
- WSL runtime dependency audit documenting the three explicitly opt-in WSL
  benchmark capture scripts.

- HCS VM create, start, shutdown, status, and delete lifecycle using a
  caller-supplied bootable VHDX.
- HCS boot-disk access grants with revocation on shutdown, deletion, failed
  creation cleanup, and backend drop.
- HCS Linux direct-boot configuration with Linux serial-driver kernel arguments.
- HCS serial console readiness detection, framed guest command execution, and
  interactive serial shell support.
- `rux guest run` for supplied kernel/initramfs artifacts.
- Ubuntu rootfs archive checksum and userspace validation, hard-link
  preservation, and systemd/serial-getty initramfs generation.
- `rux kernel build-ubuntu-initrd` for building that initramfs from an
  independently verified Ubuntu base archive.
- HCS VM ACL grants for direct-boot kernel and initrd files, with cleanup on
  create failure, shutdown, deletion, and backend drop.
- Captured serial output in readiness and command errors for boot diagnostics.
- Linux guest boot and architecture documentation with current evidence limits.

### Not verified

- Linux direct boot and guest command execution remain unverified. Current HCS
  and initramfs tests use synthetic inputs and do not start a VM. A locally
  prepared Ubuntu 24.04.5 rootfs was authenticated and used to validate
  initramfs generation, but no HCS-compatible kernel has been verified.
- The Windows host shows virtualization enabled in Task Manager and has an
  active hypervisor/WSL2 stack. The current process lacks elevation and
  Hyper-V Administrators membership. One real HCS create attempt returned
  `0x8037011B`, decoded by Windows as insufficient HCS privileges;
  optional-feature and BCD states remain unknown. No guest boot was completed;
  no Ubuntu, APT, Docker, or Linux guest compatibility is claimed.
- The generated initramfs runs the supplied Ubuntu userspace from guest memory;
  persistent distro storage and full PTY support are not implemented.
- The builder has been exercised against a local Ubuntu 24.04.5 rootfs staged
  from Canonical's signed Base archive and signed Noble APT packages. This
  validates archive generation only; it is not evidence of an HCS guest boot.

### Fixed

- HCS shutdown now falls back to forced termination when the host reports
  `0x80070032` (`ERROR_NOT_SUPPORTED`), and reports both shutdown and
  termination errors if the fallback also fails.

- HCS Linux direct boot now emits `LinuxKernelDirect` without a simultaneous
  `Uefi` chipset object; VHDX boot retains its UEFI configuration.
- Failed asynchronous HCS creation closes the returned handle without issuing
  a termination request, and primary/cleanup failures remain separately
  identified.
- Linux builds no longer report Windows-only serial-console state as dead code.
- Host diagnostics no longer infer a running hypervisor or enabled
  virtualization from service/client DLL presence; unverified capability state
  is reported as unknown.
- HCS and WHP lifecycle calls report unimplemented guest operations instead of
  claiming an HCS VM is deleted or that cleanup succeeded.
- HCS capability probing loads its client APIs from `computecore.dll` instead
  of probing the service module `vmcompute.dll`.
- HCS direct boot now grants file access to both the kernel and initrd, not
  only to VHDX boot disks.

- Initialized the Rust workspace and CLI foundation.
- Added Windows capability diagnostics and configuration handling.
- Added Phase 0 architecture and benchmark documentation.
- Added the portable hypervisor abstraction and mock lifecycle backend.
- Added Windows WHP partition initialization and partial create/delete support.
- Added `rux backend list` and `rux backend info`.

