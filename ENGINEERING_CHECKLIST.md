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

- **Implemented and verified:** Windows 10 Home build 19045 x64; HCS/WHP API
  DLLs are available and HCS exports load. Rux reports hypervisor/firmware
  state as unknown rather than deriving it from DLL presence.
- **Implemented, not verified on real hardware:** HCS create/start/shutdown/
  delete implementation using an external VHDX.
- **Blocked by host/environment:** Optional-feature inspection requires
  elevation; WMI/system hypervisor signals conflict. No real HCS VM test ran.
- **Not implemented:** Linux image provisioning, guest boot/readiness, and
  Linux command execution.

## Guest runtime

- [ ] Provide a reproducible, checksum-verified Linux guest image/kernel
  provisioning path without a WSL runtime dependency.
- [ ] Persist VM identity/configuration and manage lifecycle across CLI
  invocations.
- [ ] Add guest readiness checks and a supported command/exec channel.
- [ ] Implement guest networking and persistent storage behavior.
- [ ] Implement and test a compatible OCI/Docker Engine API inside the guest.
- [ ] Add Docker workload and cleanup integration tests.
- [ ] Integrate OxenDock through a versioned, authenticated local Rux API.

## Genuine Ubuntu guest boot gate — blocked

- [x] Audit the existing HCS direct-boot configuration, kernel checksum
  verifier, initramfs builder, and mock/unit coverage.
- [ ] Obtain and verify an upstream Linux kernel and genuine Ubuntu LTS root
  filesystem. No verified guest artifacts are present in this workspace.
- [ ] Implement a host-side serial-console client, boot health detection, guest
  command execution, interactive shell, and guest shutdown/restart handling.
- [ ] Add and pass a real Windows HCS integration test that checks
  `/etc/os-release`, `uname -a`, Bash, and standard Linux commands inside the
  Rux-managed guest. Synthetic archive/configuration tests are not boot proof.
- [ ] Do not claim Ubuntu, APT, Docker, or Linux guest compatibility before the
  end-to-end gate passes.

### Host evidence and next action (2026-12-29)

- Windows 10 Home build 19045, AMD64; WMI reported
  `VirtualizationFirmwareEnabled=False` and `VMMonitorModeExtensions=False`.
  `HypervisorPresent=True` does not prove that Rux can create a guest.
- `hcsdiag list` was denied because the current process lacks administrator or
  Hyper-V Administrators access. Querying optional-feature state also required
  elevation. No VM creation or boot was attempted.
- `wsl --status` reports an Ubuntu WSL2 default distribution; this is unrelated
  to Rux and is not accepted as guest evidence.
- Next: use a Windows runner that exposes hardware virtualization (including
  nested virtualization if applicable), grant the test account HCS access, and
  provide verified kernel/Ubuntu artifacts. Implement the console client and
  run the actual guest integration test there. Do not retry on this host until
  those prerequisites change.
- Validation on this host: `cargo fmt --all -- --check` passed;
  `cargo +1.98.0-x86_64-pc-windows-gnu check --workspace`, workspace tests
  (23 passed, one elevated WHP integration test ignored), and strict Clippy
  passed. The default 1.101 GNU build-script executables could not run on this
  host (`STATUS_ENTRYPOINT_NOT_FOUND`); the installed MSVC toolchain lacks
  `link.exe`. These are Rust workspace checks, not guest integration evidence.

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

The HCS lifecycle implementation is committed on
`feature/rux-hcs-guest-vm` (`3c4af33`, `7419d87`, `d5ede1d`). A supplied VHDX has
not been booted; this branch is not yet a usable Linux container engine and
must not be merged as a completed product milestone.
