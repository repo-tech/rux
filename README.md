# Rux

Rux is planned to be a Rust-native Linux runtime and management platform for Windows.

**Current status:** Phase 2 virtualization foundation. Rux provides a portable
hypervisor abstraction, deterministic mock lifecycle backend, Windows WHP capability
detection, and dynamic WHP partition create/setup/delete integration. It does not
yet configure virtual processors or boot Linux guests.

Rux is not WSL, WSL's frontend, Docker Desktop, a wrapper around `wsl.exe`, or a
third-party VM launcher.

## Supported development baseline

- Windows 10/11, minimum build to be finalized during Phase 0
- x86-64
- Rust 1.82 or newer
- Virtualization support: Windows Hypervisor Platform or HCS, subject to the Phase 0 ADR

## Commands

```powershell
cargo run -p rux-cli -- --version
cargo run -p rux-cli -- doctor
cargo run -p rux-cli -- info
cargo run -p rux-cli -- config
cargo run -p rux-cli -- status
```

## Build

```powershell
cargo fmt --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

See [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md), and
[SECURITY.md](SECURITY.md) for design boundaries and development phases.

