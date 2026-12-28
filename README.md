# Rux

[![CI](https://github.com/repo-tech/rux/actions/workflows/ci.yml/badge.svg)](https://github.com/repo-tech/rux/actions/workflows/ci.yml)
[![Version](https://img.shields.io/badge/version-0.2.0-blue.svg)](https://github.com/repo-tech/rux/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-green.svg)](LICENSE)

## Overview

Rux is an independent, Rust-native Linux runtime and management project for Windows.
It uses supported Windows virtualization interfaces and does not wrap WSL, Docker,
Podman, VirtualBox, VMware, or `wsl.exe`.

**Current status:** HCS VM lifecycle foundation; real Linux boot is not yet
verified.

- Portable `HypervisorBackend` lifecycle API
- Deterministic mock backend
- Windows Hypervisor Platform (WHP) discovery
- Partial WHP partition create/setup/delete integration
- HCS export and capability probing
- Process-local HCS VM lifecycle for a caller-supplied VHDX
- Kernel SHA-256 artifact verification
- Distribution catalog and local image path validation
- Versioned integration API types
- CLI backend diagnostics

Rux does not yet provision a Linux image or verify a Linux guest boot. Guest
command execution, persistent VM ownership, networking, filesystem integration,
distribution installation, and Docker Engine workloads are not implemented.
The released `v0.2.0` binary is the earlier diagnostics/foundation release; the
HCS lifecycle work is on an unreleased feature branch.

Rux is not WSL, WSL's frontend, Docker Desktop, a wrapper around `wsl.exe`, or a
third-party VM launcher.

## Development target (not yet verified end-to-end)

- Windows 10 build 18362 or newer
- x86-64
- Rust 1.82+ for source builds
- WHP support, hardware virtualization enabled in firmware
- Administrator privileges may be required to enable or verify virtualization

The current host is Windows 10 Home build 19045. HCS/WHP API availability is
verified, but feature state, VM creation, and Linux boot on this Windows edition
remain unverified.

## Commands

```powershell
cargo run -p rux-cli -- --version
cargo run -p rux-cli -- doctor
cargo run -p rux-cli -- info
cargo run -p rux-cli -- config
cargo run -p rux-cli -- status
cargo run -p rux-cli -- backend list
cargo run -p rux-cli -- backend info
```

## Build

```powershell
cargo fmt --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

See [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md), and
[SECURITY.md](SECURITY.md) for design boundaries and development phases. See
[Windows setup](docs/windows-setup.md) for host checks; API `probe-ready` does
not mean that a VM can boot.

