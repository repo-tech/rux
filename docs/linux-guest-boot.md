# Linux guest boot status

## Implemented boot configuration

The direct boot configuration uses HCS schema version 2.2 and has these
mutually exclusive fields under `VirtualMachine.Chipset`:

- Direct kernel boot: `LinuxKernelDirect` with `KernelFilePath`, `InitRdPath`,
  and `KernelCmdLine`.
- Disk boot: `Uefi` with a VHDX attached as the primary SCSI disk.

Both configurations set virtual CPU count and memory. Direct boot wires COM1
to a local named pipe and defaults to a serial kernel console and `/init`.
Rux grants HCS access to the kernel and initrd files before compute-system
creation, then revokes those ACL entries during cleanup.

## Ubuntu initramfs workflow

`rux kernel build-ubuntu-initrd` accepts an Ubuntu rootfs tar archive and an
independently supplied SHA-256. It checks archive safety and expected Ubuntu
userspace files, then packages the rootfs with an init script that mounts the
guest pseudo-filesystems and starts Ubuntu systemd. It enables a serial getty
and writes separate init and interactive-shell readiness markers.

The rootfs archive checksum is an integrity check. The caller must authenticate
the upstream archive and package repositories independently. This process has
not obtained or booted a compatible kernel artifact in this repository.

The init script creates `/dev/pts` after mounting devtmpfs because mounting
devtmpfs over `/dev` hides the initramfs's original `/dev` entries. It checks
that `/dev/pts` is a directory before mounting devpts, logs `/proc/mounts` and
`/dev` diagnostics if `mkdir -p` leaves a directory missing, and writes explicit
failure diagnostics to the serial console. Each `guest run` also writes every
serial byte read to a unique temp log and includes the final 8 KiB in serial
errors.

Two root causes were fixed to achieve the first verified Ubuntu 27.04 boot:

1. **CPIO hard-link data placement**: `write_archive_entries` now writes
   hard-link group file data on the **first** entry (`group.first()`) rather
   than the last, matching Linux `init/initramfs.c` (which skips data on
   subsequent links to the same inode). Previously, Ubuntu 27.04's 221
   hard-linked `uutils` coreutils entries unpacked as 0-byte files.
2. **Serial console without udev**: `rux-serial-console.service` is installed
   under `multi-user.target.wants/` without `BindsTo=dev-ttyS0.device`, using
   `ConditionPathExists=/dev/ttyS0` and `agetty --autologin root`.

### Verified Ubuntu 27.04 HCS boot (2026-12-30)

Command executed in an elevated PowerShell session on `feature/rux-hcs-guest-vm`:

- Kernel: `Linux 7.3.0-9-generic #9-Ubuntu SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- Init: `systemd 263-1ubuntu1` PID 1 — `Startup finished in 2.406s (kernel) + 1.145s (userspace) = 3.551s.`
- Serial login: `rux-serial-console.service` auto-logged in as `uid=0(root)`
- Framed command: `uname -a; id; cat /etc/os-release` succeeded with
  `VERSION_ID="27.04"`, `VERSION_CODENAME=tenacious`, and clean shutdown
  (`guest_shutdown_after_ms=122`).
- Note: `guest_ready_after_ms=0` was logged in that run and warrants a timing
  check before relying on startup latency metrics from that single print.

Ubuntu's `netboot/amd64/linux` and `initrd` files are intended to boot the
Ubuntu installer. Canonical's netboot instructions use those files to start
the installer and download the live-server ISO. They do not contain the
installed Ubuntu rootfs prepared by Rux, and they do not include Rux's ready
marker. Passing that pair directly to `guest run` therefore does not satisfy
the Rux Ubuntu shell workflow.

## Console and command behavior

The host creates the COM1 named pipe before starting HCS. The guest console
reader supports partial and buffered reads, a bounded 16 MiB receive buffer,
request timeouts, and loss-tolerant UTF-8 display. When readiness or a command
fails, captured serial bytes are included in the error for diagnosis.

Once the custom initramfs starts an interactive Bash login shell,
`rux guest run --command 'uname -a'` sends a quoted command through the serial
terminal and reads a framed exit status. Without `--command`, the CLI attaches
to the interactive serial shell. This is a one-shot run session. A serial
console is not a general HCS process-execution API, and Rux has no guest agent
or detached host daemon.

The current CLI does not provide separate `guest exec`, `guest list`,
`guest inspect`, `guest start`, `guest stop`, `guest restart`, or `guest delete`
commands. The HCS backend's state map and handles are process-local. A VM
manager that reopens systems, persists console ownership, and serves command
requests across CLI processes remains future work.

## Evidence levels

The test suite validates generated JSON, lifecycle error handling, console
framing, initramfs construction, and archive validation with synthetic inputs.
The ignored end-to-end test is the only test that asserts real Ubuntu output;
it has not been run successfully in this environment.

The following guest milestones are therefore unverified:

1. HCS compute-system creation with the supplied Linux kernel and initrd.
2. Kernel initialization and serial output.
3. Initramfs startup and rootfs availability.
4. Ubuntu systemd and interactive shell readiness.
5. Real `uname -a`, `/etc/os-release`, and command exit status from the guest.

Do not treat a successful HCS API call, generated initramfs, ignored test,
WSL distribution, or installer boot as evidence that Rux booted Ubuntu.

## Reproduction on a capable Windows runner

Prepare an authenticated Ubuntu rootfs archive and a Linux kernel compatible
with HCS `LinuxKernelDirect`, then build the Rux initramfs:

```powershell
cargo run -p rux-cli -- kernel build-ubuntu-initrd `
  --rootfs .\ubuntu-rootfs.tar.gz `
  --sha256 <prepared-rootfs-sha256> `
  --output .\ubuntu-initramfs.cpio.gz

cargo run -p rux-cli -- guest run `
  --kernel .\vmlinux `
  --initrd .\ubuntu-initramfs.cpio.gz `
  --name rux-ubuntu-test `
  --cpus 2 `
  --memory-mb 2048 `
  --timeout-seconds 120 `
  --command 'uname -a; cat /etc/os-release; id'
```

The end-to-end test additionally requires `RUX_LINUX_KERNEL`,
`RUX_UBUNTU_ROOTFS`, and `RUX_UBUNTU_ROOTFS_SHA256` and is invoked with:

```powershell
cargo test -p rux-cli --test hcs_ubuntu_guest -- --ignored --nocapture
```

It remains gated until a dedicated Windows runner has HCS access and suitable
verified artifacts.
