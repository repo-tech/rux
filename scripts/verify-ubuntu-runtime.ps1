param(
    [string]$RuxExe = ".\target\x86_64-pc-windows-gnu\release\rux.exe",
    [string]$Kernel = ".\target\vmlinuz-ubuntu-27.04",
    [string]$Initrd = ".\target\ubuntu-27.04-rux-initramfs-v5.cpio.gz",
    [int]$MemoryMb = 512,
    [int]$Runs = 10,
    [string]$OutputJson = ".\target\rux-boot-stability-report.json"
)

$ErrorActionPreference = "Stop"

$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this script from an elevated (Administrator) PowerShell session."
}

$probeCmd = "echo PID1=`$(cat /proc/1/comm); echo BOOT_ID=`$(cat /proc/sys/kernel/random/boot_id); echo MEM_TOTAL=`$(awk '/^MemTotal:/ {print `$2, `$3}' /proc/meminfo); echo MEM_AVAIL=`$(awk '/^MemAvailable:/ {print `$2, `$3}' /proc/meminfo); echo CGROUP_CONTROLLERS=`$(cat /sys/fs/cgroup/cgroup.controllers 2>/dev/null || echo unavailable); mkdir -p /tmp/rux-probe && echo hello > /tmp/rux-probe/file && ln -s /tmp/rux-probe/file /tmp/rux-probe/sym && ln /tmp/rux-probe/file /tmp/rux-probe/hard && test `"`$(cat /tmp/rux-probe/sym)`" = hello && test `"`$(cat /tmp/rux-probe/hard)`" = hello && rm -rf /tmp/rux-probe && echo FS_OK=1; sh -c 'sleep 0.1 & p=`$!; wait `$p; exit 7'; echo SUBEXIT=`$?; echo NET_IFACES=`$(ls /sys/class/net 2>/dev/null | tr '\n' ' '); echo OS_ID=`$(. /etc/os-release && echo `"`$ID:`$VERSION_ID`")"

$results = @()
for ($i = 1; $i -le $Runs; $i++) {
    $name = "rux-boot-$MemoryMb-$i"
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $outFile = [System.IO.Path]::GetTempFileName()
    $errFile = [System.IO.Path]::GetTempFileName()
    & $RuxExe guest run --name $name --kernel $Kernel --initrd $Initrd --memory-mb $MemoryMb --command $probeCmd 1>$outFile 2>$errFile
    $exitCode = $LASTEXITCODE
    $sw.Stop()
    $stdout = [string](Get-Content $outFile -Raw -ErrorAction SilentlyContinue)
    $stderr = [string](Get-Content $errFile -Raw -ErrorAction SilentlyContinue)
    Remove-Item $outFile, $errFile -Force -ErrorAction SilentlyContinue

    $readyMs = $null
    if ($stderr -match "guest_ready_after_ms=(\d+)") { $readyMs = [int]$Matches[1] }
    $shutdownMode = $null
    if ($stderr -match "shutdown_mode=(\S+)") { $shutdownMode = $Matches[1] }
    $shutdownMs = $null
    if ($stderr -match "guest_shutdown_after_ms=(\d+)") { $shutdownMs = [int]$Matches[1] }

    $errorTail = $null
    if ($exitCode -ne 0 -and $stderr) {
        $errorTail = $stderr.Substring([Math]::Max(0, $stderr.Length - 300)).Trim()
    }

    $entry = [ordered]@{
        run           = $i
        name          = $name
        memory_mb     = $MemoryMb
        exit_code     = $exitCode
        wall_ms       = [int]$sw.ElapsedMilliseconds
        ready_ms      = $readyMs
        shutdown_mode = $shutdownMode
        shutdown_ms   = $shutdownMs
        pid1_systemd  = [bool]($stdout -match "PID1=systemd")
        fs_ok         = [bool]($stdout -match "FS_OK=1")
        subexit_7     = [bool]($stdout -match "SUBEXIT=7")
        error         = $errorTail
    }
    $results += [pscustomobject]$entry
    Write-Host ("[{0}/{1}] exit={2} wall={3}ms ready={4}ms shutdown={5}({6}ms) pid1={7} fs={8} subexit7={9}" -f $i, $Runs, $entry.exit_code, $entry.wall_ms, $entry.ready_ms, $entry.shutdown_mode, $entry.shutdown_ms, $entry.pid1_systemd, $entry.fs_ok, $entry.subexit_7)
    if ($errorTail) { Write-Host "  err: $errorTail" }
}

$results | ConvertTo-Json -Depth 4 | Set-Content -Path $OutputJson -Encoding UTF8
Write-Host "Report written to $OutputJson"
