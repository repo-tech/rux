$ErrorActionPreference = "Continue"
$outDir = if ($args.Count -gt 0) { $args[0] } else { "benches/results/phase2" }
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
backend_initialization=BLOCKED
vm_creation=BLOCKED
vm_startup=NOT_SUPPORTED
vm_shutdown=NOT_SUPPORTED
host_memory=NOT_MEASURED
host_cpu=NOT_MEASURED
"@ | Set-Content "$outDir/status.txt"
