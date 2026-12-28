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

Run the feature query from an elevated PowerShell. These checks report host
configuration; they do not prove that Rux can create a VM or boot Linux.

```powershell
Get-CimInstance Win32_OperatingSystem |
  Select-Object Caption, Version, BuildNumber, OSArchitecture
Get-CimInstance Win32_Processor |
  Select-Object Name, VirtualizationFirmwareEnabled,
    VMMonitorModeExtensions, SecondLevelAddressTranslationExtensions
Get-CimInstance Win32_ComputerSystem |
  Select-Object HypervisorPresent
Get-WindowsOptionalFeature -Online -FeatureName HypervisorPlatform
Get-WindowsOptionalFeature -Online -FeatureName VirtualMachinePlatform
foreach ($name in 'vmcompute', 'vmms', 'hns') {
  try {
    Get-Service -Name $name -ErrorAction Stop |
      Select-Object Name, Status, StartType
  } catch {
    Write-Output "$name : unavailable ($($_.Exception.Message))"
  }
}
foreach ($path in "$env:windir\System32\WinHvPlatform.dll",
  "$env:windir\System32\computecore.dll") {
  if (Test-Path $path) {
    Get-Item $path | Select-Object FullName, Length
  } else {
    Write-Output "$path : missing"
  }
}
```

`rux backend info` distinguishes API DLL/export availability from virtualization
state. `probe-ready` means the client API loaded; it is not evidence that HCS
created a VM or that a guest booted. `virtualization_enabled: null` and
`hypervisor=unknown` mean Rux has not established those states; they are not a
negative hardware result. The `backend_candidate` display names a possible
backend, not an active VM.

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
