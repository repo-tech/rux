# Phase 2 Completion Report

## 1. Implemented architecture

Added the `rux-hypervisor` crate with:

- `HypervisorBackend`
- Typed `VmConfig`, `VmState`, `BackendCapabilities`, and `LifecycleError`
- `MockBackend` deterministic lifecycle implementation
- Backend kind discovery values

The Windows crate implements the trait for Windows Hypervisor Platform. Public APIs
contain no Windows-specific handle types.

## 2. New and modified crates

- New: `crates/rux-hypervisor`
- Modified: `crates/rux-core`
- Modified: `crates/rux-platform-windows`
- Modified: `crates/rux-cli`
- Modified: `.github/workflows/ci.yml`

## 3. Windows APIs investigated and selected

- **WHP:** selected for the independent partition foundation. Dynamic symbols used:
  `WHvCreatePartition`, `WHvSetupPartition`, and `WHvDeletePartition`.
- **HCS:** not selected for direct VM lifecycle because it adds host-compute
  service coupling. It remains a possible future alternative.
- **Hyper-V management interfaces:** investigated for management but not used.
- **Hyper-V sockets/VSock:** reserved for future host/guest protocol work, not a
  lifecycle backend requirement.

WHP alone does not provide kernel boot or a Linux guest. Virtual processor setup,
memory property configuration, kernel loading, and guest state remain in Phase 3.

## 4. Actual VM functionality

When a Windows host exposes the API and required privileges are available, Rux can:

- Detect WHP prerequisites.
- Initialize the backend abstraction.
- Validate VM name, CPU count, and memory limits.
- Create a WHP partition.
- Call `WHvSetupPartition`.
- Report `Created` state.
- Delete the partition.

Rux does not start, run, stop, or claim to run a Linux guest in Phase 2.

## 5. Mock test results

The mock suite covers initialization, configuration, duplicate creation, lifecycle
transitions, resource limits, missing VMs, cleanup, and initialization failure.

Validation run: 5 mock hypervisor tests passed, plus 2 passing Windows
platform tests. The real WHP partition test was ignored.

## 6. Real integration test results

The real WHP test is implemented and ignored by default because this machine:

- Is Windows build 19045.
- Reports a hypervisor and `vmcompute.dll`.
- Has no confirmed elevated WHP feature state.
- Lacks a configured real virtualization test runner.

Status: `BLOCKED` until elevated integration is available.

## 7. Benchmarks

Metric | Status
---|---
Environment manifest | CAPTURED
Backend initialization | BLOCKED
VM creation | BLOCKED
VM startup | NOT SUPPORTED
VM shutdown | NOT SUPPORTED
Host memory | NOT MEASURED
Host CPU | NOT MEASURED

No performance claim is made. Capture scripts preserve machine-readable evidence.

## 8. Known limitations

- No virtual processor execution.
- No kernel image loading or Linux boot.
- No persistent CLI VM state store.
- No real guest networking or filesystem.
- No privilege elevation performed.
- Real integration test is runner/elevation-dependent.

## 9. Git

- Implementation commit: `36ec80e`
- Documentation commit: `73d2e81`
- Branch: `main`
- Push status: pushed successfully to `origin/main`.

## 10. Next phase

Phase 3 should implement:

- VM property configuration and virtual processor setup.
- Compatible kernel acquisition and verification.
- Partition memory mapping and CPU lifecycle.
- Kernel boot parameters and boot diagnostics.
- Real cold/warm startup and shutdown measurements.
