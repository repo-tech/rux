# Rux Architecture

## Current implementation boundary

Rux is a Cargo workspace with a host-neutral core, configuration crate,
Windows platform integration, and CLI. The current feature branch includes a
process-local HCS VM lifecycle, an HCS Linux direct-boot configuration, kernel
artifact verification, and a restricted initramfs builder. These foundations
do not yet establish a usable Linux guest: no verified kernel or Ubuntu
root-filesystem artifacts, guest console client, boot health detection, or
command/shell channel is integrated, and no Linux boot has been verified.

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

## Linux guest boot evidence boundary

The initramfs builder's tests use synthetic archives and verify archive
validation and `newc` output only. HCS configuration tests verify JSON
generation only. Neither is a guest boot test. Unit and mock tests must remain
reported separately from an elevated, virtualization-capable Windows HCS
integration run that boots a verified Ubuntu userspace and executes guest
commands.

On 2026-12-29, the available Windows 10 Home 19045 host reported
`VirtualizationFirmwareEnabled=False` and `VMMonitorModeExtensions=False` via
WMI. HCS VM inspection returned an insufficient-privileges error, and querying
Windows optional-feature state required elevation. No Rux VM boot was attempted.
The next gate is a Windows runner with virtualization exposed and HCS access,
verified kernel/Ubuntu artifacts, and an implemented serial-console client;
the boot and command acceptance tests must then run inside that Rux-managed VM.

