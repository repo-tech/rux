# Rux Roadmap

## Completed

- Phase 0: repository, environment, architecture, threat model.
- Phase 1: Rust workspace, CLI, configuration, diagnostics.
- Phase 2: hypervisor abstraction, mock backend, WHP foundation.

## Phase 3 in progress

- Repository and architecture audit: complete
- HCS capability probing: implemented
- Kernel artifact checksum verification: implemented
- Distribution catalog and image validation: implemented
- Versioned integration API types: implemented
- Real Linux kernel acquisition and boot: blocked pending elevated runner/artifacts
- Guest command execution: not implemented
- Persistent distribution storage: not implemented
- Docker guest workflow: not implemented
- OxenDock SDK transport: not implemented

## Phase 3 completion condition

No completion claim is valid until a real Linux kernel boots on a configured
Windows virtualization runner and independent guest commands return measured
results.
