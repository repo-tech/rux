$ErrorActionPreference = "Continue"
$outDir = if ($args.Count -gt 0) { $args[0] } else { "benches/results/phase3" }
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
Get-CimInstance Win32_OperatingSystem |
    Select-Object Caption,Version,BuildNumber,FreePhysicalMemory,TotalVisibleMemorySize |
    ConvertTo-Json |
    Set-Content "$outDir/windows.json"
Get-CimInstance Win32_Processor |
    Select-Object Name,NumberOfCores,NumberOfLogicalProcessors |
    ConvertTo-Json |
    Set-Content "$outDir/cpu.json"
wsl.exe --version 2>&1 | Set-Content "$outDir/wsl-version.txt"
wsl.exe --status 2>&1 | Set-Content "$outDir/wsl-status.txt"
@"
cold_boot=BLOCKED
warm_boot=BLOCKED
shutdown=BLOCKED
guest_readiness=BLOCKED
idle_ram=NOT_MEASURED
idle_cpu=NOT_MEASURED
filesystem=NOT_MEASURED
network=NOT_MEASURED
"@ | Set-Content "$outDir/status.txt"
