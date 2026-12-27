# Rux Architecture

## Current implementation boundary

Rux is a Cargo workspace with a host-neutral core, configuration crate,
Windows platform detector, and CLI. No VM or Linux kernel backend is implemented
yet.

## Phase 2 runtime boundary

```text
CLI / SDK
    |
Core lifecycle API
    |
Host-neutral HypervisorBackend trait
    |
Mock backend or Windows WHP implementation
    |
Linux kernel and guest
```

## Phase 0 backend decision

**Selected direction:** Windows Hypervisor Platform (WHP) for the initial backend.

Rationale:

- It exposes a partition API suitable for an independent Rust VM implementation.
- It can be isolated behind a host-neutral lifecycle interface.
- It avoids HCS dependency coupling and avoids `wsl.exe`.
- It requires Windows feature activation and hardware virtualization support.

HCS remains a fallback candidate only if a technical prototype proves WHP unable to
meet lifecycle or integration requirements. This decision is recorded as an ADR and
must be confirmed by a real API prototype before production implementation.

## IPC and guest communication

The initial host/guest protocol will be versioned and independent of WSL. The
initial transport candidates are HCS vsock-style facilities or Windows named pipes,
with protocol framing evaluated in the implementation phase.

## Security boundaries

- Host and guest remain separate trust domains.
- Guest artifacts are never executed by an implicit privileged host process.
- Downloads require checksum verification.
- Archive extraction uses allowlists and canonical path checks.
- Unsafe FFI is isolated in platform crates.

