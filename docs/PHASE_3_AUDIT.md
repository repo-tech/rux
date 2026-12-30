# Phase 3 Repository Audit

## Repository state

- Primary branch: `main`
- Latest pre-Phase-3 commit: `3dd3355`
- Latest tag/release: `v0.2.0`; its `rux.exe` is the Phase 2 diagnostics
  foundation, not the current HCS lifecycle.
- Current development branch: `feature/rux-hcs-guest-vm`
- Existing CI: Linux portable and Windows jobs
- Existing license: Apache-2.0

## Existing completed functionality

- Phase 1: Cargo workspace, CLI, configuration, Windows capability detection.
- Phase 2: host-neutral `HypervisorBackend`, mock backend, WHP partition probe,
  partial partition create/setup/delete, backend CLI commands.
- Existing Windows platform support is not a Linux boot implementation.

## Incomplete functionality

The repository does not contain Linux kernel acquisition, initramfs setup,
virtual disk management, virtual processor execution, guest command transport,
distribution installation, persistent guest storage, Docker integration, or a
real Linux boot test.

## Phase 3 selected architecture

- Retain the host-neutral `rux-hypervisor` trait.
- Select HCS as the preferred real guest lifecycle candidate for Windows because
  it provides compute-system lifecycle APIs and can create Linux VMs through
  documented JSON configurations.
- Retain WHP as a lower-level fallback and for future direct partition control.
- Do not use WSL2 or Docker Desktop as Rux dependencies.
- Docker Engine remains guest software and has no Rux runtime dependency.

## Current machine blocker

The development machine exposes `computecore.dll`, `vmcompute.dll`, and
`WinHvPlatform.dll`. HCS client APIs are provided by `computecore.dll`;
`vmcompute.dll` is the service module and does not expose the complete client
API. Feature state cannot be confirmed from a non-elevated process. Real Linux
boot requires elevated or dedicated Windows virtualization access and verified
kernel, initramfs, disk, HCS schema, and guest configuration artifacts.

## HCS lifecycle implementation status

The Windows backend now uses the HCS client API in `computecore.dll` to create,
start, shut down, report process-local status for, and delete compute systems
from a supplied bootable VHDX. It grants the VM access to that disk before
creation and revokes that access after shutdown/deletion and on handled create
failures. The required grant/revoke exports are present in this machine's
`computecore.dll`.

This is not evidence that the disk is bootable or that a Linux guest started.
Rux does not yet provision a kernel, initramfs, root filesystem, persistent
service, guest readiness channel, guest command API, networking, or Docker
Engine. VM handles/state are in-process and are lost when the backend exits.

## Development host verification

Read-only checks on 2026-12-28 observed Windows 10 Home Single Language,
build 19045, x64, with an Intel Core i3-7020U. `vmcompute` and HNS were running;
the `vmms` service was absent. `WinHvPlatform.dll` and `computecore.dll` are
present, and Rux can load the HCS client exports.

Host virtualization signals conflict: `systeminfo` and
`Win32_ComputerSystem.HypervisorPresent` report a hypervisor, while
`Win32_Processor` reports firmware virtualization, VM monitor extensions, and
SLAT as false; `IsProcessorFeaturePresent` returned false for the documented
SLAT (20) and firmware virtualization (21) feature checks as well. Optional-
feature queries failed because this process is not elevated. Therefore
BIOS/firmware and Windows feature state remain unresolved, and no actual VM
creation or Linux boot has been verified. DLL presence must not be treated as
proof of hypervisor readiness.

The current CLI reports `hypervisor=unknown` and `virtualization_enabled: null`
when it cannot establish those states. This avoids presenting a client API DLL
as proof that a VM can run.
