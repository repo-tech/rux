# Performance & Memory Measurements

Only **actually measured** values are recorded here. Do not add estimated or
unverified numbers.

## Hardware baseline

- CPU: Intel Core i3-7020U @ 2.30 GHz (1 vCPU assigned to guest)
- Guest RAM configured: `512 MiB` (default `runtime.memory_mb = 512`)
- Host RAM: 12 GB class target machine
- Backend: Windows HCS (`LinuxKernelDirect`)

## Measured Ubuntu 27.04 boot (`rux-ubuntu-27-04-v5`, 2026-12-30)

Source: elevated PowerShell run of `rux guest run` on `feature/rux-hcs-guest-vm`.

| Metric | Measured Value |
| --- | --- |
| Linux kernel init (`systemd` report) | `2.406s` |
| Ubuntu 27.04 userspace init (`systemd` report) | `1.145s` |
| Total `systemd` startup finished | `3.551s` |
| Guest forced shutdown after command | `122 ms` |
| Initramfs build time (cold, uncached ~49 MB rootfs) | `~1m 40s` (`task-106`, `task-135`) |

## Pending measurements (not yet collected)

- Warm cache restore time (`rux kernel build-ubuntu-initrd` cache hit)
- Host Rux process idle RSS / working set
- Guest idle, active, and peak memory inside Ubuntu
- Memory after guest shutdown
- Side-by-side WSL2 comparison on identical hardware and workloads
