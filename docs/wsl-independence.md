# WSL dependency audit

Rux runtime, build, test, and CI code does not launch `wsl.exe`, register or
import a WSL distribution, read a WSL filesystem path, or use Docker Desktop's
WSL backend. HCS/Hyper-V remains the Windows virtualization backend; removing a
WSL distribution requirement does not remove that host requirement.

| Reference | Purpose | Runtime dependency? |
| --- | --- | --- |
| `benches/scripts/capture-wsl.ps1` | Manually records WSL version, status, and distro list for comparison | No; opt-in benchmark tooling |
| `benches/scripts/capture-phase2.ps1` | Captures historical Phase 2 host and WSL baseline data | No; opt-in benchmark tooling |
| `benches/scripts/capture-phase3.ps1` | Captures historical Phase 3 host and WSL baseline data | No; opt-in benchmark tooling |
| Benchmark and phase reports | Historical environment and comparison notes | No; documentation only |
| Ubuntu initramfs builder | Packages a caller-provided Ubuntu rootfs archive | No WSL dependency, but it is not yet a Rux-owned rootfs workflow |

The current `rux guest run` path requires the caller to supply a compatible
kernel and an initramfs. The repository does not yet provide a Rux-owned kernel
artifact or a minimal rootfs build pipeline, so the overall independent runtime
mission is not complete. No actual guest boot or memory saving is claimed.

The CLI defaults to 1 virtual CPU and 512 MiB guest memory. Guest memory can be
configured from 512 MiB through 2 GiB, with a 120 second startup timeout and a
15 second shutdown timeout. These settings are requested HCS guest resources;
they are not host working-set measurements.
