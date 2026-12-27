# Changelog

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

- Initialized the Rust workspace and CLI foundation.
- Added Windows capability diagnostics and configuration handling.
- Added Phase 0 architecture and benchmark documentation.
- Added the portable hypervisor abstraction and mock lifecycle backend.
- Added Windows WHP partition initialization and partial create/delete support.
- Added `rux backend list` and `rux backend info`.

