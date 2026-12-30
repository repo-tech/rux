# Rux Architecture

## Current implementation boundary

Rux is a Cargo workspace with a host-neutral core, configuration crate,
Windows platform integration, and CLI. The current feature branch includes a
process-local HCS VM lifecycle, Linux direct boot, a named-pipe serial console,
guest readiness and command framing, and a builder that validates a supplied
Ubuntu LTS rootfs archive before creating a systemd-based initramfs. These
implementations have synthetic unit-test coverage only. The builder was
exercised with a locally prepared Ubuntu 24.04.5 rootfs authenticated from
Canonical's signed Base manifest and packages from authenticated Noble
repositories. There is no verified HCS-compatible kernel, and no Rux-managed
Linux boot has been verified.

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

## Windows guest execution path

The current prototype is a one-shot HCS direct-boot process:

```text
Windows CLI -> HCS LinuxKernelDirect -> supplied Linux kernel
            -> generated Ubuntu initramfs -> systemd -> serial getty
            -> HCS ComPort named pipe -> command/interactive serial shell
```

`rux kernel build-ubuntu-initrd` checks the caller-provided archive SHA-256,
Ubuntu `ID` and LTS `VERSION_ID`, and required systemd, Bash, APT, dpkg, gpgv,
shell, mount, grep, and serial-getty paths. Ubuntu Base archives are minimal;
systemd and gpgv must be installed from authenticated Ubuntu repositories
before packaging the rootfs. The builder preserves tar metadata and hard links,
then adds a minimal init script that mounts proc/sys/dev/devpts/cgroup2 and
starts systemd. The Rux readiness marker is emitted by the interactive login
shell, after which the serial getty provides an interactive root shell. A
successful build validates archive shape and integrity, not publisher
provenance or kernel compatibility.

The CLI guest run currently keeps the rootfs in initramfs memory and deletes
the HCS compute system when the session ends. It does not provide persistent
root storage, distribution registration, networking/DNS validation, or a full
PTY implementation. The actual host-to-kernel-to-Ubuntu-to-command path still
requires an elevated, virtualization-capable Windows integration run.

## Phase 0 backend decision

**Selected direction:** Windows Hypervisor Platform (WHP) for the initial
general-purpose backend; HCS direct boot is the current Linux guest prototype.

Rationale:

- It exposes a partition API suitable for an independent Rust VM implementation.
- It can be isolated behind a host-neutral lifecycle interface.
- It avoids HCS dependency coupling and avoids `wsl.exe`.
- It requires Windows feature activation and hardware virtualization support.

HCS direct boot is being evaluated as an independent supported Windows path;
it does not require Hyper-V Manager. Backend production selection remains
subject to a successful guest integration prototype.

## IPC and guest communication

The current HCS console transport uses a local named pipe configured as the
HCS serial `ComPort`. Readiness is an explicit guest marker, and command
requests use shell-quoted input and per-request completion markers. This is a
serial shell protocol, not a general-purpose authenticated local API or a full
PTY protocol; its behavior must be validated against a real HCS guest.

## Security boundaries

- Host and guest remain separate trust domains.
- Guest artifacts are never executed by an implicit privileged host process.
- Downloads require checksum verification.
- Archive extraction uses allowlists and canonical path checks.
- Unsafe FFI is isolated in platform crates.

## Linux guest boot evidence boundary

HCS configuration tests verify JSON generation only; they are not guest boot
tests. Unit and mock tests must remain reported separately from an elevated,
virtualization-capable Windows HCS integration run that boots a verified Ubuntu
userspace and executes guest commands.

The available Windows 10 Home 19045 host's Task Manager reports virtualization
enabled, and the hypervisor, WSL2, `WslService`, and `vmcompute` are active.
Conflicting WMI virtualization fields are not treated as definitive. The
current process is not elevated and lacks Hyper-V Administrators membership;
`hcsdiag list` was denied, and one real HCS create attempt returned
`0x8037011B`, which Windows decodes as insufficient HCS privileges. This
identifies an access-control blocker, not disabled firmware virtualization.
Optional-feature and BCD states remain unknown because the queries require
elevation. No BIOS or boot changes were made. The Ubuntu 24.04.5 rootfs was
authenticated from Canonical's signed checksum manifest, augmented with
systemd and gpgv from authenticated Noble APT repositories, and successfully
converted to an initramfs; the kernel-to-guest boot remains unverified. The
next gate is to grant HCS access, inspect optional-feature/BCD state from an
elevated process, and rerun the real guest acceptance test. WSL2 output is not
Rux guest evidence.

