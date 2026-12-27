# Rux API 1.0

This document describes the initial Rust SDK and JSON-compatible integration contract.

## Version

```json
{"major":1,"minor":0}
```

## Runtime health

Returns API version, runtime status, Linux boot support, WSL dependency, and Docker
dependency. The current Phase 3 implementation reports Linux boot support as
`false` and no WSL or Docker dependency.

## Distribution catalog

Returns Alpine, Debian, and Ubuntu catalog entries with official source URLs.
Catalog entries do not mean that image installation or Linux boot is complete.

## Docker status

Supported states:

- `NotInstalled`
- `InstalledStopped`
- `Running`
- `Unknown`

Docker is never reported as available until a real guest probe confirms it.
