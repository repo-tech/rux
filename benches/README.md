# Rux Benchmarks

WSL2 is an optional comparison baseline, not a Rux runtime dependency. Its
capture scripts explicitly invoke `wsl.exe`; do not run them when validating
that Rux starts without WSL. See [the dependency audit](../docs/wsl-independence.md).

## Baseline collection

Use `benches/scripts/capture-windows.ps1` and, only when collecting an optional
WSL2 baseline, `capture-wsl.ps1`. Raw output must be retained. Failed and
unavailable measurements must be labeled, not omitted. No memory savings claim
is valid until Rux process working set, VM worker memory, guest allocation, and
idle memory have been measured on the same workload and host.

