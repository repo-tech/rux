$ErrorActionPreference = "Continue"
$outDir = if ($args.Count -gt 0) { $args[0] } else { "benches/results" }
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
Get-CimInstance Win32_OperatingSystem |
    Select-Object Caption,Version,BuildNumber,FreePhysicalMemory,TotalVisibleMemorySize |
    ConvertTo-Json |
    Set-Content "$outDir/windows.json"
Get-CimInstance Win32_Processor |
    Select-Object Name,NumberOfCores,NumberOfLogicalProcessors |
    ConvertTo-Json |
    Set-Content "$outDir/cpu.json"
Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='C:'" |
    Select-Object Size,FreeSpace |
    ConvertTo-Json |
    Set-Content "$outDir/disk.json"
