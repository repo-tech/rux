# Phase 3 Completion Report

## Status

**PARTIAL / BLOCKED.** The Windows HCS backend now implements VM lifecycle
operations for a caller-supplied VHDX, but no real Linux guest boot has been
demonstrated.

## Git and CI

- Implementation commit: `3bf9ebc`
- Branch: `main`
- Push status: pushed to `origin/main`
- Linux CI: passed
- Windows CI: passed
- CI run: https://github.com/repo-tech/rux/actions/runs/52146617003

## Implemented

- Repository, architecture, and capability audit.
- HCS backend discovery and required-export probing.
- HCS create, start, shutdown, status, and delete calls using the documented
  UEFI/SCSI VHDX configuration.
- Per-VM boot-disk access grants, with revocation on shutdown, deletion, and
  failed creation cleanup.
- WHP and HCS remain separate behind `HypervisorBackend`.
- Kernel artifact metadata and SHA-256 verification.
- Alpine, Debian, and Ubuntu catalog entries.
- Local distribution image path validation.
- Versioned API 1.0 Rust types.
- OxenDock integration contract documentation.
- CLI commands:
  - `rux backend list`
  - `rux backend info`
  - `rux distro list`
  - `rux kernel verify --path <path>`
  - `rux api info`

## Tests

- Windows GNU workspace check: passed
- Windows GNU workspace tests: passed
- 16 unit tests passed; 1 real WHP test ignored
- Strict Windows GNU Clippy: passed
- Release CLI build: passed
- Real kernel boot test: not executable
- Real distribution install test: blocked
- Docker guest workload test: blocked

## Current HCS lifecycle follow-up

- Local `cargo fmt --all`, Windows GNU workspace tests, and strict Clippy passed
  after adding the supplied-VHDX HCS lifecycle.
- The test run reported 16 passed and 1 ignored test. The GNU linker emitted
  `.drectve` warnings; tests and Clippy still completed successfully.
- The local `computecore.dll` export table contains the HCS lifecycle and
  VM-access grant/revoke APIs.
- These checks do not create an HCS VM or prove the supplied disk can boot.

## Benchmarks

All Phase 3 Linux boot and WSL2 comparison metrics are `BLOCKED` or
`NOT MEASURED` because no real Rux Linux guest exists.

## External blockers

- The current process cannot confirm elevated Windows feature state.
- No verified upstream kernel and initramfs/root filesystem set is included.
- No configured elevated Windows virtualization integration runner is available.
- Real HCS or WHP guest boot and command transport are not implemented.

## Known remaining work

- Acquire and verify an upstream Linux kernel.
- Acquire and verify initramfs and distribution root filesystems.
- Build persistent virtual disks.
- Provision a verified, bootable Linux VHDX; Rux currently accepts one but does
  not build or download it.
- Configure virtual processors and memory.
- Implement guest readiness and command execution.
- Implement distribution lifecycle persistence.
- Implement filesystem and network integration.
- Add Docker guest detection and optional workload tests.
- Make HCS VM ownership and lifecycle persistent across CLI/process restarts.

## Next milestone

Before Phase 3 can be marked complete, one configured Windows virtualization
runner must demonstrate actual guest boot and execute `uname`, `/etc/os-release`,
`id`, `mount`, and `ps`.
