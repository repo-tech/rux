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

The repository includes kernel artifact checksum verification, a distribution
catalog, HCS export probing, a versioned API contract, and process-local HCS VM
lifecycle code. The current feature branch also contains an HCS Linux
direct-boot configuration and a restricted initramfs builder. Existing boot
tests validate configuration and archive construction with synthetic fixtures;
they do not start a VM. There is no verified Ubuntu rootfs or kernel artifact,
guest console client, health detection, or guest command/shell channel, and real
Linux boot has not been verified.

## Future boot workflow

1. On a virtualization-capable Windows runner with authorized HCS access,
   acquire and verify an upstream Linux kernel and genuine Ubuntu LTS userspace.
2. Validate CPU, memory, storage, and network configuration.
3. Create a persistent virtual disk.
4. Build a HCS or WHP guest configuration.
5. Start the compute system or partition.
6. Connect the serial console and wait for a guest readiness signal.
7. Verify `/etc/os-release`, `uname -a`, Bash, and standard Linux commands
   through the guest channel; support interactive I/O and shutdown.
8. Persist state and recover from crashes only after the actual guest path works.

No Ubuntu, APT, Docker, or Linux guest compatibility claim is supported until
that end-to-end path passes on the real Windows VM backend.
