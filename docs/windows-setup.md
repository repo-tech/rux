# Windows Virtualization Setup

Rux Phase 2 uses Windows Hypervisor Platform (WHP). It does not use `wsl.exe`,
WSL distributions, Docker, or third-party virtualization products.

## Requirements

- Windows 10 build 18362 or newer
- x86-64 processor with hardware virtualization enabled in firmware
- Windows Hypervisor Platform enabled
- Administrator access may be required to enable features and confirm firmware state
- `C:\Windows\System32\WinHvPlatform.dll`

Feature activation is not performed automatically. Use Windows Features or an
elevated setup process documented by your organization.

## Diagnostics

```powershell
rux doctor
rux backend list
rux backend info
rux status
```

`RequiresElevation` means Rux cannot confirm all hypervisor and firmware state
without elevated access. `status=unavailable` means the selected host capability
is not usable.

## Integration test

The real WHP partition test is intentionally ignored by default:

```powershell
cargo test -p rux-platform-windows real_whp_partition_can_be_created_and_deleted -- --ignored
```

Run it only on an elevated, dedicated, virtualization-enabled Windows runner.
