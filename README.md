# Rux

[![CI](https://github.com/repo-tech/rux/actions/workflows/ci.yml/badge.svg)](https://github.com/repo-tech/rux/actions/workflows/ci.yml)
[![Version](https://img.shields.io/badge/version-0.2.0-blue.svg)](https://github.com/repo-tech/rux/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-green.svg)](LICENSE)

## Overview

Rux is an independent, Rust-native Linux runtime and management project for Windows.
It uses supported Windows virtualization interfaces and does not wrap WSL, Docker,
Podman, VirtualBox, VMware, or `wsl.exe`.

**Current status:** an HCS direct-boot guest path, serial command channel, and
Ubuntu LTS initramfs builder are implemented and covered by synthetic tests.
No Rux-managed Linux boot has been verified yet.

- Portable `HypervisorBackend` lifecycle API
- Deterministic mock backend
- Windows Hypervisor Platform (WHP) discovery
- Partial WHP partition create/setup/delete integration
- HCS export and capability probing
- Process-local HCS VM lifecycle for a caller-supplied VHDX
- HCS Linux direct-boot configuration and serial-console device wiring
- HCS serial readiness detection, command execution, and interactive serial shell
- Ubuntu LTS rootfs archive validation and systemd-based initramfs generation
- Kernel and rootfs SHA-256 verification
- Distribution catalog and local image path validation
- Versioned integration API types
- CLI backend diagnostics

The direct-boot and initramfs unit tests use synthetic fixtures; they do not
verify that HCS can boot a supplied kernel or that Ubuntu commands execute.
HCS direct-kernel documents use `LinuxKernelDirect` without a `Uefi` chipset
object; VHDX boot documents continue to use UEFI.
There are no verified upstream kernel/rootfs artifacts in the repository and
no successful Rux guest boot. A locally prepared Ubuntu 24.04.5 rootfs was
authenticated from Canonical's signed Base manifest, augmented with packages
from authenticated Noble repositories, and used to validate initramfs
generation; no HCS-compatible kernel has been verified. The initramfs
currently places the rootfs in guest memory; persistent distro storage,
networking, restartable distribution management, filesystem integration,
Docker Engine workloads, and full PTY support are not implemented. Do not claim
Ubuntu, APT, Docker, or Linux guest compatibility until a real HCS integration
run passes.
The released `v0.2.0` binary is the earlier diagnostics/foundation release; the
HCS lifecycle work is on an unreleased feature branch.

Rux is not WSL, WSL's frontend, Docker Desktop, a wrapper around `wsl.exe`, or a
third-party VM launcher.

## Development target (not yet verified end-to-end)

- Windows 10 build 18362 or newer
- x86-64
- Rust 1.82+ for source builds
- WHP support, hardware virtualization enabled in firmware
- Administrator privileges may be required to enable or verify virtualization

The current host is Windows 10 Home build 19045, with Intel VT-x shown as
enabled in Task Manager; `HypervisorPresent=True`, WSL2, and the HCS services
are also active. `Win32_Processor` reports firmware virtualization, VM monitor
extensions, and SLAT as false, conflicting with those signals; this is
inconclusive rather than proof that firmware virtualization is disabled. The
current Rux process is not elevated and lacks
Hyper-V Administrators membership. One direct HCS create attempt returned
`0x8037011B`, which Windows decodes as insufficient HCS privileges; this is a
confirmed permission blocker, not evidence that firmware virtualization is
disabled. Optional-feature and BCD states remain unverified because those
queries require elevation. No BIOS or boot setting has been changed. WSL2
Ubuntu is not evidence of a Rux guest boot.

## Commands

```powershell
cargo run -p rux-cli -- --version
cargo run -p rux-cli -- doctor
cargo run -p rux-cli -- info
cargo run -p rux-cli -- config
cargo run -p rux-cli -- status
cargo run -p rux-cli -- backend list
cargo run -p rux-cli -- backend info
```

After preparing an Ubuntu LTS rootfs with systemd and APT signature verification
support from authenticated Ubuntu repositories, independently verify its
archive checksum and the compatible Linux kernel, then create an initramfs and
start a guest:

```powershell
cargo run -p rux-cli -- kernel build-ubuntu-initrd `
  --rootfs .\ubuntu-rootfs.tar.gz --sha256 <prepared-rootfs-sha256> `
  --output .\ubuntu-initramfs.cpio.gz
cargo run -p rux-cli -- guest run --kernel .\vmlinux `
  --initrd .\ubuntu-initramfs.cpio.gz --name rux-ubuntu `
  --command "cat /etc/os-release && uname -a && bash --version"
```

Ubuntu Base archives are intentionally minimal and do not include systemd or
gpgv; install those packages through a trusted Ubuntu package workflow before
building the rootfs archive. Verify the source archive signatures and APT
repository metadata during preparation, then calculate the hash of the prepared
archive. The builder's checksum check is an integrity check only; it does not
authenticate the archive's publisher. The guest run requires HCS access. Do not
treat successful image construction, command help output, synthetic tests, or
WSL output as guest-boot evidence.

## Build

```powershell
cargo fmt --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

See [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md), and
[SECURITY.md](SECURITY.md) for design boundaries and development phases. See
[Windows setup](docs/windows-setup.md) for host checks; API `probe-ready` does
not mean that a VM can boot.

