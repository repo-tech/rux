# Rux architecture

```text
Windows CLI
  -> host-neutral HypervisorBackend
       -> HCS VM implementation (Windows)
       -> WHP partition prototype (Windows)
       -> mock backend (tests)
  -> LinuxKernelDirect + caller-provided kernel/initramfs
  -> HCS COM1 named pipe
  -> supplied userspace shell (only when the supplied initramfs provides it)
```

## HCS boot path

The HCS backend builds a schema 2.2 compute-system document for direct Linux
boot. The `Chipset` object contains `LinuxKernelDirect` with the kernel path,
initrd path, and command line. The virtual COM1 device uses a host named pipe.
The UEFI VHDX path is a separate schema 2.1 document and does not include
`LinuxKernelDirect`.

Before creating the compute system, Rux canonicalizes the selected boot files
and calls `HcsGrantVmAccess` for every file HCS must read: the VHDX for disk
boot, or both the kernel and initrd for direct boot. It revokes those grants on
creation failure, shutdown, deletion, and backend drop. Cleanup failures are
reported alongside the operation failure.

The process-local backend owns HCS handles and tracks the lifecycle state of
VMs it created. It does not currently reopen or enumerate systems in separate
CLI invocations. Closing the HCS handle and persistent management are not
implemented as a guest manager service.

## Console and userspace

`HcsSerialListener` binds the named pipe before HCS starts the guest. The
console reader handles buffered and partial reads, enforces an output limit,
and preserves captured serial output when readiness or command processing
fails. `rux guest run` can attach interactively or send one shell command over
the guest's serial getty and return its output and exit status.

The Ubuntu initramfs builder adds an init script, systemd, an auto-login serial
getty, and Rux readiness markers to a caller-provided, checksum-verified Ubuntu
rootfs archive. Rux does not currently supply its own kernel or root filesystem
build. These host-side checks and synthetic tests do not prove the kernel can
boot under HCS or that the guest reaches userspace.

WSL has no runtime role. Three optional benchmark scripts invoke `wsl.exe` to
capture a comparison baseline; see [the WSL audit](wsl-independence.md).

## Current boundaries

- No real Linux guest boot has been verified.
- The Ubuntu netboot `linux` and `initrd` pair is installer media. Ubuntu's
  documented netboot flow uses it to start an installer and fetch an ISO; it is
  not the installed root filesystem expected by Rux's serial shell workflow.
- Separate `guest exec`, `guest list`, `guest inspect`, `guest start`,
  `guest stop`, `guest restart`, and `guest delete` commands are not available.
- The guest command path is serial-terminal based. There is no guest agent,
  persistent daemon, PTY implementation, or independent stdout/stderr channel.
- The WHP backend does not yet set up virtual processors or boot a kernel.

The real integration test is ignored by default and requires a Windows HCS
runner plus independently verified kernel and Ubuntu rootfs artifacts. See
[Linux guest boot](linux-guest-boot.md) and [Windows setup](windows-setup.md).
