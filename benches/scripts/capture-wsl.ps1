$ErrorActionPreference = "Continue"
$outDir = if ($args.Count -gt 0) { $args[0] } else { "benches/results" }
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
wsl.exe --version 2>&1 | Set-Content "$outDir/wsl-version.txt"
wsl.exe --status 2>&1 | Set-Content "$outDir/wsl-status.txt"
wsl.exe -l -v 2>&1 | Set-Content "$outDir/wsl-distributions.txt"
