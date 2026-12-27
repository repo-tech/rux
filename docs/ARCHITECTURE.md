# Rux Phase 3 Architecture

```text
Windows Host
  -> rux-cli / rux-api SDK
  -> Rux runtime manager
  -> Host-neutral HypervisorBackend
       -> Windows HCS implementation
       -> Windows WHP implementation
       -> Mock implementation
  -> Linux kernel + initramfs/rootfs
  -> Linux guest agent and shell
  -> Alpine / Debian / Ubuntu
  -> Optional Docker Engine
```

## Ownership boundaries

Rux owns host virtualization, VM lifecycle, guest boot state, resource limits,
and distribution storage. Linux distributions remain genuine guest systems.
Docker Engine is optional guest software. OxenDock is an external consumer and
is not a dependency of Rux.

## Current implementation

The repository now includes kernel artifact checksum verification, a distribution
catalog, HCS export probing, a versioned API contract, and mock lifecycle tests.
It does not yet claim real Linux boot.

## Future boot workflow

1. Acquire and verify an upstream Linux kernel and initramfs/root filesystem.
2. Validate CPU, memory, storage, and network configuration.
3. Create a persistent virtual disk.
4. Build a HCS or WHP guest configuration.
5. Start the compute system or partition.
6. Wait for guest readiness through a versioned host/guest protocol.
7. Execute commands and stream output.
8. Persist state and recover from crashes.
