# Phase 3 Completion Report

## Status

**PARTIAL / BLOCKED.** The repository now contains the infrastructure needed for
the next boot implementation, but the acceptance criterion for real Linux boot
was not demonstrated on this machine.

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
- 13 unit tests passed; 1 real WHP test ignored
- Strict Windows GNU Clippy: passed
- Release CLI build: passed
- Real kernel boot test: not executable
- Real distribution install test: blocked
- Docker guest workload test: blocked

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
- Configure HCS VM JSON or WHP partition properties.
- Configure virtual processors and memory.
- Implement guest readiness and command execution.
- Implement distribution lifecycle persistence.
- Implement filesystem and network integration.
- Add Docker guest detection and optional workload tests.

## Next milestone

Before Phase 3 can be marked complete, one configured Windows virtualization
runner must demonstrate actual guest boot and execute `uname`, `/etc/os-release`,
`id`, `mount`, and `ps`.
