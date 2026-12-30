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

## 10 consecutive cold boots (`verify-ubuntu-runtime.ps1`, 512 MiB, 2026-12-30)

Source: elevated PowerShell run of `.\scripts\verify-ubuntu-runtime.ps1 -MemoryMb 512 -Runs 10` on `feature/rux-hcs-guest-vm` (`beabfed`).

- Result: **10 / 10 passed** (`exit_code=0`, `pid1_systemd=true`, `fs_ok=true`, `subexit_7=true`, `error=null` on every run)
- `ready_ms` (median of 10): **`8138.5 ms`** (Run 1 cold host: `40905 ms`; Runs 2–10 range: `6733–9751 ms`)
- `wall_ms` (median of 10): **`8923 ms`** (Run 1 cold host: `44466 ms`; Runs 2–10 range: `7391–10862 ms`)
- `shutdown_ms` (median of 10): **`128 ms`** (range: `104–461 ms`)
- `shutdown_mode`: `hcs-forced` on all 10 runs (one-shot `guest run`; direct-boot Linux returns `0x80070032` for `HcsShutDownComputeSystem`)

| Run | `wall_ms` | `ready_ms` | `shutdown_ms` | `shutdown_mode` | Checks (`pid1`/`fs`/`subexit7`) |
| --- | ---: | ---: | ---: | --- | --- |
| 1 | 44466 | 40905 | 223 | `hcs-forced` | pass / pass / pass |
| 2 | 8822 | 8031 | 140 | `hcs-forced` | pass / pass / pass |
| 3 | 9024 | 8246 | 217 | `hcs-forced` | pass / pass / pass |
| 4 | 8353 | 7667 | 115 | `hcs-forced` | pass / pass / pass |
| 5 | 10862 | 9751 | 461 | `hcs-forced` | pass / pass / pass |
| 6 | 8561 | 7759 | 124 | `hcs-forced` | pass / pass / pass |
| 7 | 9627 | 8973 | 104 | `hcs-forced` | pass / pass / pass |
| 8 | 7529 | 6947 | 132 | `hcs-forced` | pass / pass / pass |
| 9 | 7391 | 6733 | 107 | `hcs-forced` | pass / pass / pass |
| 10 | 9727 | 8711 | 120 | `hcs-forced` | pass / pass / pass |

## Persistent guest lifecycle verification (`--keep-alive`, 512 MiB, 2026-12-30)

Source: elevated PowerShell (`rux guest run --keep-alive`, `rux guest list`, two sequential `rux guest exec` calls, `rux guest stop`) on `feature/rux-hcs-guest-vm`.

- **Guest reuse confirmed:** identical `boot_id` (`da93114c-1bbb-496d-96c5-40d5e51b4a37`) and `machine_id` (`2f4604c09c93455aac9d21c3403d6bb7`) across sequential `rux guest exec` calls without reboot.
- **Guest memory (`free -h`, 512 MiB HCS configured):**
  - `Mem`: `386Mi` total, `220Mi` used, `168Mi` free, `154Mi` shared, `158Mi` buff/cache, `165Mi` available
  - `Swap`: `0B`
- **Guest filesystems (`df -h`):** `devtmpfs 166M /dev`, `tmpfs 194M /run`, `194M /dev/shm`, `194M /tmp` (initramfs/pseudo-fs only; persistent writable rootfs/VHDX not yet mounted).
- **Shutdown:** `rux guest stop rux-p` reported `shutdown_mode=guest-graceful elapsed_ms=0` (request-send duration; note Terminal 1 performs final HCS teardown).

## Pending measurements (not yet collected)

- Warm cache restore time (`rux kernel build-ubuntu-initrd` cache hit)
- Host Rux process idle RSS / working set
- Guest idle, active, and peak memory inside Ubuntu
- Memory after guest shutdown
- Side-by-side WSL2 comparison on identical hardware and workloads
