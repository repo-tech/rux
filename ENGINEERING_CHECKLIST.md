# Rux Engineering Checklist

## Direction

- [x] Target an independent Linux VM through Windows HCS; do not make WSL or
  Docker Desktop runtime dependencies.
- [ ] Keep guest Linux, container-engine, and OxenDock integration claims gated
  on real end-to-end evidence.

## HCS VM foundation

- [x] Audit branch, tags, architecture, and working tree; `v0.2.0` is the latest
  release (`rux.exe` plus SHA256SUMS). It has no installer and predates the
  feature-branch HCS lifecycle.
- [x] Probe HCS client APIs from `computecore.dll`.
- [x] Report unsupported/unimplemented lifecycle operations honestly.
- [x] Create, start, shut down, inspect process-local status, and delete an HCS
  compute system from a caller-supplied VHDX.
- [x] Grant the VM access to its boot disk and revoke it on handled cleanup
  paths.
- [x] Validate current diagnostics changes locally with formatting, Windows
  workspace check, full workspace tests (18 passed, 1 existing WHP integration
  test ignored because it requires an elevated integration runner), strict
  Clippy, and release CLI build.
- [x] Pass hosted Linux strict Clippy after the Linux-only helper gating fix
  (CI run `52304693649`, commit `d5ede1d`).
- [x] Pass hosted Windows CI for the HCS lifecycle branch (CI run
  `52304693649`, commit `d5ede1d`).
- [x] Pass hosted Windows and Linux CI for the unknown-state diagnostics fix
  (CI run `52311092080`, commit `a461e9f`).
- [ ] Boot a verified Linux VHDX on a virtualization-enabled Windows runner.

## Windows host evidence

- **Implemented and verified:** Windows 10 Home build 19045 x64; Task Manager
  reports virtualization enabled. `HypervisorPresent=True`, WSL2, `WslService`,
  `vmcompute`, HCS/WHP API DLLs, and HCS exports are present. `Win32_Processor`
  reports firmware virtualization, VM monitor extensions, and SLAT as false;
  these WMI values conflict with Task Manager and the active hypervisor and do
  not establish that firmware virtualization is disabled.
- **Implemented, not verified on real hardware:** HCS create/start/shutdown/
  delete implementation, direct-boot configuration, serial channel, and
  systemd-based Ubuntu initramfs builder.
- **Blocked by host permissions/artifacts:** Current process is not elevated
  and lacks Hyper-V Administrators membership; `hcsdiag list` was denied and
  one direct HCS create attempt returned `0x8037011B`, decoded as insufficient
  privileges. Optional-feature and BCD states remain unknown. No guest boot
  completed.
- **Not implemented:** persistent root filesystem, distro lifecycle, guest
  networking/DNS, full PTY, and import/export.

## Guest runtime

- [ ] Provide a reproducible, checksum-verified Linux guest image/kernel
  provisioning path without a WSL runtime dependency. The Ubuntu initramfs
  builder validates a provided rootfs archive, but official artifact
  acquisition/provenance and compatible kernel verification remain open.
- [ ] Persist VM identity/configuration and manage lifecycle across CLI
  invocations.
- [ ] Promote the one-shot serial channel into persistent distro lifecycle and
  restart handling.
- [x] Implement the HCS serial readiness marker, command completion framing,
  and interactive serial-shell client; covered by synthetic/local tests only.
- [ ] Implement guest networking and persistent storage behavior.
- [ ] Implement and test a compatible OCI/Docker Engine API inside the guest.
- [ ] Add Docker workload and cleanup integration tests.
- [ ] Integrate OxenDock through a versioned, authenticated local Rux API.

## Genuine Ubuntu guest boot gate — blocked

- [x] Audit the existing HCS direct-boot configuration, kernel checksum
  verifier, and configuration unit coverage.
- [x] Add an Ubuntu LTS initramfs builder that checks the expected archive
  checksum, validates Ubuntu/systemd/APT/gpgv/Bash paths, preserves hard links,
  starts systemd, and enables a serial getty.
- [x] Add `rux guest run` and serial readiness/command execution path. These
  changes have not been verified against a running HCS guest.
- [x] Authenticate Canonical's Ubuntu 24.04.5 Base archive and prepare a local
  rootfs with systemd and gpgv from authenticated Noble APT repositories.
- [ ] Obtain and verify an upstream Linux kernel compatible with HCS
  `LinuxKernelDirect`. No kernel artifact has been verified for this guest.
- [ ] Boot a real HCS guest, prove `/etc/os-release`, `uname -a`, Bash and
  standard command execution, and validate shutdown/restart on Windows.
- [x] Add an ignored Windows HCS integration test and a manually gated
  self-hosted CI job for the guest acceptance commands.
- [ ] Run and pass the real Windows HCS integration test. Synthetic HCS
  configuration tests are not boot proof.
- [ ] Do not claim Ubuntu, APT, Docker, or Linux guest compatibility before the
  end-to-end gate passes.

### Host evidence and next action (2026-12-29)

- Windows 10 Home build 19045, AMD64; Task Manager reports virtualization
  enabled. WSL2, the Windows hypervisor, `WslService`, and `vmcompute` are
  active. `Win32_Processor` reports firmware virtualization, VM monitor
  extensions, and SLAT as false, conflicting with Task Manager and
  `HypervisorPresent=True`; these WMI fields are inconclusive.
- The current process is not elevated and lacks Hyper-V Administrators
  membership. `hcsdiag list`, optional-feature inspection, and BCD inspection
  were not possible at this privilege level. One HCS create attempt returned
  `0x8037011B`, decoded by Windows as insufficient access; no guest boot
  completed. No BIOS/boot settings were modified.
- Canonical's signed Ubuntu 24.04.5 Base checksum manifest was verified; the
  rootfs was augmented with systemd and gpgv from Ubuntu Noble's authenticated
  APT repositories. The systemd initramfs builder successfully processed this
  real package-based rootfs. This does not verify a Linux boot or guest command.
- `wsl --status` reports an Ubuntu WSL2 default distribution; this is unrelated
  to Rux and is not accepted as guest evidence.
- Next, in Administrator PowerShell, grant HCS access:
  `Add-LocalGroupMember -Group "Hyper-V Administrators" -Member "DESKTOP-0I411MQ\himan"`.
  Sign out/in and restart VS Code, then verify `whoami /groups` includes that
  group. In elevated PowerShell, inspect
  `Get-WindowsOptionalFeature -Online -FeatureName VirtualMachinePlatform,Microsoft-Windows-Subsystem-Linux,HypervisorPlatform`,
  `bcdedit /enum '{current}'`, and `hcsdiag list`. Do not change BIOS/BCD or
  disable security features without a separate explicit decision.
- Obtain official Ubuntu/kernel artifacts, verify their upstream signatures
  and checksums, build the initramfs, then run `rux guest run` under an
  authorized HCS account. If HCS denies access after group refresh, preserve
  the exact HRESULT and investigate service/feature state before retrying.
- Validation on this host: formatting, `cargo check --workspace`, strict
  Clippy, 7 kernel tests, and 17 tests across the other runnable crates passed.
  Windows HCS tests and the ignored guest integration test compile, but the
  GNU Windows platform test executable cannot start because its test harness
  imports `KERNEL32!WakeByAddressSingle`, which is not exported by this host's
  `kernel32.dll` (`STATUS_ENTRYPOINT_NOT_FOUND`); use the MSVC CI runner for
  those tests. The HCS integration test remains unrun due to the confirmed
  privilege blocker and no verified HCS-compatible kernel. These checks are
  not guest boot evidence.

## Reliability, security, and release

- [ ] Add fault-injection tests for HCS creation, timeout, shutdown, and ACL
  cleanup failures.
- [ ] Audit privilege boundaries, local API access control, and boot-image
  provenance.
- [ ] Measure startup, idle resource use, and streaming/workload responsiveness
  against a documented baseline.
- [ ] Complete Windows/Linux CI and add macOS support only if the architecture
  warrants it.
- [ ] Prepare installers, upgrade/uninstall behavior, and release notes after
  end-to-end gates pass.

## Evidence boundary

The HCS lifecycle implementation is on `feature/rux-hcs-guest-vm`. No supplied
VHDX or Linux kernel has been booted; this branch is not yet a usable Linux
container engine and must not be merged as a completed product milestone.
