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

- HCS VM create, start, shutdown, status, and delete lifecycle using a
  caller-supplied bootable VHDX.
- HCS boot-disk access grants with revocation on shutdown, deletion, failed
  creation cleanup, and backend drop.
- HCS Linux direct-boot configuration, serial-console device wiring, and
  restricted gzip-tar to `newc` initramfs construction foundations.

### Not verified

- Linux direct boot and guest command execution remain unverified. Current
  initramfs/HCS tests use synthetic inputs and do not start a VM. No verified
  Ubuntu userspace/kernel artifacts or guest console client are present.
- The available Windows host reports firmware virtualization and VM monitor
  extensions unavailable, and HCS inspection requires elevated or Hyper-V
  Administrators access. No VM boot was attempted; no Ubuntu, APT, Docker, or
  Linux guest compatibility is claimed.

### Fixed

- Host diagnostics no longer infer a running hypervisor or enabled
  virtualization from service/client DLL presence; unverified capability state
  is reported as unknown.
- HCS and WHP lifecycle calls report unimplemented guest operations instead of
  claiming an HCS VM is deleted or that cleanup succeeded.
- HCS capability probing loads its client APIs from `computecore.dll` instead
  of probing the service module `vmcompute.dll`.

- Initialized the Rust workspace and CLI foundation.
- Added Windows capability diagnostics and configuration handling.
- Added Phase 0 architecture and benchmark documentation.
- Added the portable hypervisor abstraction and mock lifecycle backend.
- Added Windows WHP partition initialization and partial create/delete support.
- Added `rux backend list` and `rux backend info`.

