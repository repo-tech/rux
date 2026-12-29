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
