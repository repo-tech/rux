# Roadmap

Rux follows the implementation phases documented in the master engineering prompt.

## Phase 0: complete

- Repository and machine audit
- WSL2 comparison baseline availability
- Architecture decision record
- Initial threat model and benchmark design

## Phase 1: complete

- Cargo workspace
- CLI foundation
- Configuration and logging
- Platform capability detection
- Diagnostic commands

Gate: clean build, CLI diagnostics, unit tests, and Windows CI. **Passed.**

## Phase 2: complete for implemented foundation

- Portable backend trait and typed lifecycle API
- Deterministic mock backend
- Windows WHP discovery and dynamic partition API integration
- Partial partition create/setup/delete workflow
- Backend CLI diagnostics

Real virtual processor execution and Linux boot remain Phase 3.

## Phase 3: in progress

- Repository audit and architecture documentation
- HCS/WHP candidate validation
- Kernel and distribution artifact foundations
- Versioned public API and SDK contract
- Real Linux boot: blocked; current host reports firmware virtualization and
  VM monitor extensions unavailable, and HCS inspection requires elevated or
  Hyper-V Administrators access.
- Verified Ubuntu kernel/rootfs artifacts, serial-console client, guest health
  detection, and command/shell execution: pending. Unit tests cover only
  synthetic initramfs construction and HCS configuration generation.
- Distribution lifecycle: pending until genuine guest boot and command
  execution pass on the Windows HCS backend.
- Docker guest workflows: pending

Subsequent phases begin only after the current phase gate is met.

