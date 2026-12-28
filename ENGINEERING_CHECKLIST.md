# Rux Engineering Checklist

## Direction

- [x] Target an independent Linux VM through Windows HCS; do not make WSL or
  Docker Desktop runtime dependencies.
- [ ] Keep guest Linux, container-engine, and OxenDock integration claims gated
  on real end-to-end evidence.

## HCS VM foundation

- [x] Probe HCS client APIs from `computecore.dll`.
- [x] Report unsupported/unimplemented lifecycle operations honestly.
- [x] Create, start, shut down, inspect process-local status, and delete an HCS
  compute system from a caller-supplied VHDX.
- [x] Grant the VM access to its boot disk and revoke it on handled cleanup
  paths.
- [x] Validate Windows workspace tests, strict Clippy, and release CLI build
  locally.
- [x] Pass hosted Linux strict Clippy after the Linux-only helper gating fix
  (CI run `52304693649`, commit `d5ede1d`).
- [x] Pass hosted Windows CI for the HCS lifecycle branch (CI run
  `52304693649`, commit `d5ede1d`).
- [ ] Boot a verified Linux VHDX on a virtualization-enabled Windows runner.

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
